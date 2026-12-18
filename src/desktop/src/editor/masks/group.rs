//! Composing a mask from several shapes, as the Mac's `MaskCompositionSection`: a layer's
//! mask becomes an ordered group whose shapes add to, subtract from or intersect what
//! came before. The shape in hand is the one the handles and the Feather slider move.
use gpui::{accesskit::Role, div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use raw_core::types::{LocalAdjustment, Mask, MaskCombine, MaskComponent, MaskGroup, Point2};

use super::{fresh, Shape, Slide};
use crate::{
    app::Browser,
    editor::{panel::slider_inset, Editor},
    icons::icon,
    theme::{editor, radius, space},
};

const LABEL_SIZE: f32 = 12.0;
const NOTE_SIZE: f32 = 11.0;
const ROW_HEIGHT: f32 = 32.0;

fn held(group: &MaskGroup, component: usize) -> usize {
    component.min(group.components.len().saturating_sub(1))
}

/// The shape in hand: the layer's own, or the chosen one of its group.
pub(super) fn leaf(mask: &Mask, component: usize) -> &Mask {
    match mask {
        Mask::Group(group) => group
            .components
            .get(held(group, component))
            .map_or(mask, MaskComponent::mask),
        other => other,
    }
}

pub(super) fn with_leaf(mask: &Mask, component: usize, edit: impl FnOnce(&Mask) -> Mask) -> Mask {
    let Mask::Group(group) = mask else {
        return edit(mask);
    };
    let at = held(group, component);
    let replaced = group
        .components
        .get(at)
        .and_then(|old| MaskComponent::new(edit(old.mask()), old.combine, old.invert));
    let Some(replaced) = replaced else {
        return mask.clone();
    };
    let mut group = group.clone();
    group.components[at] = replaced;
    Mask::Group(group)
}

pub(super) fn opacity(layer: &LocalAdjustment) -> Option<f32> {
    match &layer.mask {
        Mask::Group(group) => Some(group.opacity * 100.0),
        _ => None,
    }
}

pub(super) fn set_opacity(layer: &mut LocalAdjustment, percent: f32) {
    if let Mask::Group(group) = &mut layer.mask {
        group.opacity = percent / 100.0;
    }
}

/// A shape added to a mask starts where the Mac starts it, clear of the first one.
fn added(shape: Shape, display: (u32, u32)) -> Mask {
    match shape {
        Shape::Linear => Mask::Linear {
            start: Point2::new(0.5, 0.15),
            end: Point2::new(0.5, 0.55),
            feather: 0.5,
        },
        Shape::Radial => fresh(shape, display).mask,
    }
}

fn shape_name(mask: &Mask, index: usize) -> String {
    let kind = match mask {
        Mask::Linear { .. } => "Linear",
        Mask::Radial { .. } => "Radial",
        Mask::Bitmap { .. } => "Subject",
        Mask::Everywhere => "Whole photo",
        Mask::Brush { .. } | Mask::Group(_) => "Shape",
    };
    format!("{kind} {}", index + 1)
}

#[derive(Clone, Copy)]
enum Choice {
    Combine(MaskCombine),
    ShapeInverted(bool),
    MaskInverted(bool),
}

impl Editor {
    pub fn mask_shape(&self) -> Option<&Mask> {
        Some(leaf(&self.selected_mask()?.1.mask, self.masks.component))
    }

    pub fn mask_group(&self) -> Option<&MaskGroup> {
        match &self.selected_mask()?.1.mask {
            Mask::Group(group) => Some(group),
            _ => None,
        }
    }

    fn mask_component(&self) -> Option<(usize, &MaskComponent)> {
        let group = self.mask_group()?;
        let at = held(group, self.masks.component);
        Some((at, group.components.get(at)?))
    }

    /// One undo step.
    fn edit_selected_mask(&mut self, edit: impl FnOnce(&Mask) -> Option<Mask>) {
        let Some(index) = self.masks.selected else {
            return;
        };
        self.edit_masks(|layers| {
            if let Some(layer) = layers.get_mut(index) {
                if let Some(mask) = edit(&layer.mask) {
                    layer.mask = mask;
                }
            }
        });
        self.save();
    }

    fn edit_group(&mut self, edit: impl FnOnce(&mut MaskGroup)) {
        self.edit_selected_mask(|mask| {
            let Mask::Group(group) = mask else {
                return None;
            };
            let mut group = group.clone();
            edit(&mut group);
            Some(Mask::Group(group))
        });
    }

    /// One undo step; the new shape is the one in hand. A layer with one shape becomes
    /// a group of two.
    pub fn add_mask_shape(&mut self, shape: Shape) {
        let Some(display) = self.session().map(|session| session.source.display) else {
            return;
        };
        let Some(new) = MaskComponent::new(added(shape, display), MaskCombine::Add, false) else {
            return;
        };
        self.edit_selected_mask(|mask| {
            let mut group = match mask {
                Mask::Group(group) => group.clone(),
                first => MaskGroup::new(vec![MaskComponent::new(
                    first.clone(),
                    MaskCombine::Add,
                    false,
                )?]),
            };
            group.components.push(new);
            Some(Mask::Group(group))
        });
        self.masks.component = self
            .mask_group()
            .map_or(0, |group| group.components.len().saturating_sub(1));
    }

    /// One undo step. The last shape of a group stays.
    pub fn remove_mask_shape(&mut self, index: usize) {
        let before = self.mask_component().map(|(at, _)| at);
        self.edit_group(|group| {
            if group.components.len() > 1 && index < group.components.len() {
                group.components.remove(index);
            }
        });
        self.masks.component = before.map_or(0, |at| if index < at { at - 1 } else { at });
    }

    fn choose(&mut self, choice: Choice) {
        let Some((at, _)) = self.mask_component() else {
            return;
        };
        self.edit_group(|group| match choice {
            Choice::Combine(combine) => group.components[at].combine = combine,
            Choice::ShapeInverted(inverted) => group.components[at].invert = inverted,
            Choice::MaskInverted(inverted) => group.invert = inverted,
        });
    }
}

impl Browser {
    fn mask_choices(
        &self,
        label: &'static str,
        choices: Vec<(&'static str, bool, Choice)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let width = if choices.len() > 2 { 204.0 } else { 148.0 };
        let chips = choices.into_iter().map(|(name, on, choice)| {
            self.chip(
                format!("editor-mask-{label}-{name}"),
                name,
                format!("{label}: {name}"),
                (on, false),
                (theme.active, LABEL_SIZE),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.choose(choice);
                    cx.notify();
                }
            }))
        });
        div()
            .px(px(slider_inset()))
            .py(px(space(1)))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(space(1)))
            .child(
                div()
                    .text_size(px(LABEL_SIZE))
                    .text_color(theme.ink_muted)
                    .child(label),
            )
            .child(div().w(px(width)).flex().gap(px(space(0))).children(chips))
            .into_any_element()
    }

    fn mask_shape_rows(
        &self,
        group: &MaskGroup,
        chosen: usize,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = &self.theme;
        let alone = group.components.len() == 1;
        group
            .components
            .iter()
            .enumerate()
            .map(|(index, component)| {
                let name = SharedString::from(shape_name(component.mask(), index));
                let how = if component.invert {
                    format!("{} \u{b7} inverted", component.combine.name())
                } else {
                    component.combine.name().to_owned()
                };
                let on = index == chosen;
                let remove = (!alone).then(|| {
                    div()
                        .id(("editor-mask-shape-delete", index))
                        .role(Role::Button)
                        .aria_label(format!("Delete {name}"))
                        .p(px(space(0)))
                        .rounded(px(radius("control")))
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.line))
                        .child(icon("delete", 16.0, theme.ink_muted))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(editor) = this.editor.as_mut() {
                                editor.remove_mask_shape(index);
                                cx.notify();
                            }
                        }))
                });
                div()
                    .id(("editor-mask-shape", index))
                    .role(Role::ListItem)
                    .aria_label(format!("{name}, {how}"))
                    .aria_selected(on)
                    .mx(px(editor("panel_row_inset")))
                    .pl(px(space(3)))
                    .pr(px(space(2)))
                    .h(px(ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .gap(px(space(1)))
                    .rounded(px(radius("control")))
                    .text_size(px(LABEL_SIZE))
                    .cursor_pointer()
                    .when(on, |row| {
                        row.bg(theme.active.opacity(0.18))
                            .text_color(theme.active)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(name)
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(NOTE_SIZE))
                            .text_color(theme.ink_muted)
                            .child(how),
                    )
                    .children(remove)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.end_mask_slide();
                            editor.masks.component = index;
                            cx.notify();
                        }
                    }))
                    .into_any_element()
            })
            .collect()
    }

    /// The rows that compose the selected layer's mask; none for a brush, which no
    /// reader models inside a group.
    pub(super) fn mask_group_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let Some(state) = self.editor.as_ref() else {
            return Vec::new();
        };
        let Some((_, layer)) = state.selected_mask() else {
            return Vec::new();
        };
        if matches!(layer.mask, Mask::Brush { .. }) {
            return Vec::new();
        }
        let add = |id, label, shape: Shape| {
            self.mask_button(id, label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.add_mask_shape(shape);
                        cx.notify();
                    }
                }))
        };
        let adding = div()
            .px(px(slider_inset()))
            .py(px(space(1)))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(LABEL_SIZE))
                    .text_color(theme.ink_muted)
                    .child("Add a shape"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(space(1)))
                    .child(add("editor-mask-shape-add-linear", "Linear", Shape::Linear))
                    .child(add("editor-mask-shape-add-radial", "Radial", Shape::Radial)),
            )
            .into_any_element();
        let composed =
            state
                .mask_group()
                .zip(state.mask_component())
                .map(|(group, (at, component))| {
                    let combine = MaskCombine::ALL
                        .map(|combine| {
                            (
                                combine.name(),
                                component.combine == combine,
                                Choice::Combine(combine),
                            )
                        })
                        .to_vec();
                    let inverted = |on: bool, choice: fn(bool) -> Choice| {
                        vec![
                            ("Normal", !on, choice(false)),
                            ("Inverted", on, choice(true)),
                        ]
                    };
                    let mut rows = self.mask_shape_rows(group, at, cx);
                    rows.push(self.mask_choices("Combine", combine, cx));
                    rows.push(self.mask_choices(
                        "Shape",
                        inverted(component.invert, Choice::ShapeInverted),
                        cx,
                    ));
                    rows.push(self.mask_choices(
                        "Whole mask",
                        inverted(group.invert, Choice::MaskInverted),
                        cx,
                    ));
                    rows.extend(
                        state
                            .mask_value(Slide::Opacity)
                            .map(|opacity| self.mask_slider(Slide::Opacity, opacity, cx)),
                    );
                    rows
                });
        std::iter::once(adding)
            .chain(composed.into_iter().flatten())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_shape_makes_a_group_and_each_change_is_one_undo_step() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = crate::editor::curve::tests::editor(&folder);
        editor.open_masks();
        editor.add_mask(Shape::Radial);
        assert!(editor.mask_group().is_none());

        editor.add_mask_shape(Shape::Linear);
        let group = editor.mask_group().unwrap();
        assert_eq!(group.components.len(), 2);
        assert!(matches!(group.components[0].mask(), Mask::Radial { .. }));
        assert_eq!(editor.masks.component, 1);
        assert!(matches!(editor.mask_shape(), Some(Mask::Linear { .. })));

        editor.choose(Choice::Combine(MaskCombine::Subtract));
        editor.choose(Choice::ShapeInverted(true));
        editor.choose(Choice::MaskInverted(true));
        editor.masks.held = Some(Slide::Feather);
        editor.set_mask(Slide::Feather, 20.0);
        editor.set_mask(Slide::Opacity, 40.0);
        editor.end_mask_slide();
        let group = editor.mask_group().unwrap();
        assert_eq!(group.components[1].combine, MaskCombine::Subtract);
        assert!(group.components[1].invert && group.invert);
        assert_eq!(group.opacity, 0.4);
        assert!(
            matches!(group.components[1].mask(), Mask::Linear { feather, .. } if *feather == 0.2)
        );
        assert!(
            matches!(group.components[0].mask(), Mask::Radial { feather, .. } if *feather == 0.5)
        );

        editor.remove_mask_shape(0);
        assert_eq!(editor.masks.component, 0);
        assert_eq!(editor.mask_group().unwrap().components.len(), 1);
        editor.remove_mask_shape(0);
        assert_eq!(editor.mask_group().unwrap().components.len(), 1);
        assert!(editor.undo());
        assert_eq!(editor.mask_group().unwrap().components.len(), 2);
    }
}
