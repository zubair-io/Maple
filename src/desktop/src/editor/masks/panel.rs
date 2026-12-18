//! The Mask tool's panel: the layer list, the selected layer's shape controls and its
//! local sliders.
use gpui::{
    accesskit::Role, canvas, div, prelude::*, px, relative, AnyElement, Context, Div, FontWeight,
    MouseButton, MouseDownEvent, MouseMoveEvent, SharedString, Stateful, Window,
};
use raw_core::types::{local_adjustment::controls::LOCAL_CONTROLS, Mask};

use super::{group, layer_name, Shape, Slide};
use crate::{
    app::Browser,
    chrome::eyebrow,
    editor::panel::{slider_inset, track_fraction, THUMB, TRACK_HEIGHT},
    icons::icon,
    theme::{editor, radius, space},
};

const LABEL_SIZE: f32 = 12.0;
const NOTE_SIZE: f32 = 11.0;
const ROW_HEIGHT: f32 = 32.0;

fn shown(slide: Slide, value: f32) -> String {
    if slide.spec().step < 1.0 {
        format!("{value:.2}")
    } else {
        format!("{value:.0}")
    }
}

impl Browser {
    pub(in crate::editor) fn open_mask_tool(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.open_masks();
            cx.notify();
        }
    }

    fn slide_mask_to(&mut self, slide: Slide, x: f32, window: &Window, cx: &mut Context<Self>) {
        let width = self.editor_width(window);
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let measured = editor.masks.tracks.borrow().get(&slide).copied();
        let fraction = measured.map_or_else(
            || track_fraction(x, width),
            |track| ((x - f32::from(track.origin.x)) / f32::from(track.size.width)).clamp(0.0, 1.0),
        );
        let spec = slide.spec();
        editor.set_mask(slide, spec.min + fraction * (spec.max - spec.min));
        cx.notify();
    }

    pub(in crate::editor) fn drag_mask(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag_brush(event, cx) {
            return;
        }
        if event.pressed_button == Some(MouseButton::Left) && self.drag_mask_handle(event, cx) {
            return;
        }
        let held = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.masks.grabbed.is_some());
        if held {
            self.release_mask(cx);
            return;
        }
        let Some(slide) = self.editor.as_ref().and_then(|editor| editor.masks.held) else {
            return;
        };
        if event.pressed_button == Some(MouseButton::Left) {
            self.slide_mask_to(slide, f32::from(event.position.x), window, cx);
        } else {
            self.release_mask(cx);
        }
    }

    pub(in crate::editor) fn release_mask(&mut self, cx: &mut Context<Self>) {
        self.release_brush(cx);
        if let Some(editor) = self
            .editor
            .as_mut()
            .filter(|it| it.masks.held.is_some() || it.masks.grabbed.is_some())
        {
            editor.end_mask_slide();
            cx.notify();
        }
    }

    pub(in crate::editor) fn mask_slider(
        &self,
        slide: Slide,
        value: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let spec = slide.spec();
        let span = spec.max - spec.min;
        let at = ((value - spec.min) / span).clamp(0.0, 1.0);
        let origin = (-spec.min / span).clamp(0.0, 1.0);
        let (tracks, keyed) = self
            .editor
            .as_ref()
            .map(|editor| {
                (
                    editor.masks.tracks.clone(),
                    editor.masks.keyed == Some(slide),
                )
            })
            .unwrap_or_default();
        let bar = |left: f32, width: f32| {
            div()
                .absolute()
                .top(px(TRACK_HEIGHT / 2.0 - 1.0))
                .left(relative(left))
                .w(relative(width))
                .h(px(2.0))
        };
        let track = div()
            .relative()
            .h(px(TRACK_HEIGHT))
            .child(
                canvas(
                    move |bounds, _, _| {
                        tracks.borrow_mut().insert(slide, bounds);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(bar(0.0, 1.0).rounded_full().bg(theme.line))
            .child(bar(at.min(origin), (at - origin).abs()).bg(theme.marker))
            .child(
                div()
                    .absolute()
                    .top(px((TRACK_HEIGHT - THUMB) / 2.0))
                    .left(relative(at))
                    .ml(px(-THUMB / 2.0))
                    .size(px(THUMB))
                    .rounded_full()
                    .bg(theme.ink)
                    .when(keyed, |thumb| thumb.border_2().border_color(theme.marker)),
            );
        div()
            .id(SharedString::from(format!(
                "editor-mask-slider-{}",
                spec.label
            )))
            .role(Role::Slider)
            .aria_label(spec.label)
            .aria_numeric_value(f64::from(value))
            .aria_min_numeric_value(f64::from(spec.min))
            .aria_max_numeric_value(f64::from(spec.max))
            .aria_numeric_value_step(f64::from(spec.step))
            .px(px(slider_inset()))
            .py(px(space(1)))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    let Some(editor) = this.editor.as_mut() else {
                        return;
                    };
                    editor.masks.held = Some(slide);
                    editor.masks.keyed = Some(slide);
                    if event.click_count == 2 {
                        editor.set_mask(slide, slide.spec().default);
                        editor.end_mask_slide();
                        cx.notify();
                        return;
                    }
                    this.slide_mask_to(slide, f32::from(event.position.x), window, cx);
                }),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(LABEL_SIZE))
                    .child(spec.label)
                    .child(div().text_color(theme.ink_muted).child(shown(slide, value))),
            )
            .child(track)
            .into_any_element()
    }

    pub(in crate::editor) fn mask_button(
        &self,
        id: &'static str,
        label: &'static str,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .px(px(space(2)))
            .py(px(space(0) + 2.0))
            .rounded(px(radius("control")))
            .border_1()
            .border_color(theme.line)
            .text_size(px(LABEL_SIZE))
            .cursor_pointer()
            .hover(|style| style.bg(theme.line))
            .child(label)
    }

    fn mask_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let Some(state) = self.editor.as_ref() else {
            return Vec::new();
        };
        let selected = state.masks.selected;
        state
            .mask_layers()
            .iter()
            .enumerate()
            .map(|(index, layer)| {
                let name = SharedString::from(layer_name(layer, index));
                let chosen = selected == Some(index);
                let remove = div()
                    .id(("editor-mask-delete", index))
                    .role(Role::Button)
                    .aria_label(format!("Delete {name}"))
                    .p(px(space(0)))
                    .rounded(px(radius("control")))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.line))
                    .child(icon("delete", 16.0, theme.ink_muted))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.delete_mask(index);
                            cx.notify();
                        }
                    }));
                div()
                    .id(("editor-mask-layer", index))
                    .role(Role::ListItem)
                    .aria_label(name.clone())
                    .aria_selected(chosen)
                    .mx(px(editor("panel_row_inset")))
                    .px(px(space(2)))
                    .h(px(ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_between()
                    .rounded(px(radius("control")))
                    .text_size(px(LABEL_SIZE))
                    .cursor_pointer()
                    .when(chosen, |row| {
                        row.bg(theme.active.opacity(0.18))
                            .text_color(theme.active)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(name)
                    .child(remove)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.masks.selected = Some(index);
                            editor.masks.component = 0;
                            cx.notify();
                        }
                    }))
                    .into_any_element()
            })
            .collect()
    }

    fn mask_invert_row(&self, inverted: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let choices = [(false, "Inside"), (true, "Outside")].map(|(choice, name)| {
            self.chip(
                format!("editor-mask-{name}"),
                name,
                format!("Adjust {name}"),
                (choice == inverted, false),
                (theme.active, LABEL_SIZE),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.set_mask_inverted(choice);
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
            .child(
                div()
                    .text_size(px(LABEL_SIZE))
                    .text_color(theme.ink_muted)
                    .child("Adjust"),
            )
            .child(
                div()
                    .w(px(148.0))
                    .flex()
                    .gap(px(space(0)))
                    .children(choices),
            )
            .into_any_element()
    }

    pub(in crate::editor) fn mask_panel(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let state = self.editor.as_ref().filter(|editor| editor.masking())?;
        let theme = &self.theme;
        state.masks.forget_tracks();
        let add = |id, label, shape: Shape| {
            self.mask_button(id, label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.add_mask(shape);
                        cx.notify();
                    }
                }))
        };
        let header = div()
            .min_h(px(f32::from(raw_core::airport_tokens::AIRPORT_TARGET)))
            .px(px(editor("panel_row_inset")))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(NOTE_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.ink_muted)
                    .child(eyebrow("Mask")),
            )
            .child(
                div()
                    .flex()
                    .gap(px(space(1)))
                    .items_center()
                    .child(
                        div()
                            .text_size(px(LABEL_SIZE))
                            .text_color(theme.ink_muted)
                            .child("Add"),
                    )
                    .child(
                        add("editor-mask-add-linear", "Linear", Shape::Linear)
                            .aria_label("Add Linear"),
                    )
                    .child(
                        add("editor-mask-add-radial", "Radial", Shape::Radial)
                            .aria_label("Add Radial"),
                    )
                    .child(
                        self.mask_button("editor-mask-add-brush", "Brush")
                            .aria_label("Add Brush")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(editor) = this.editor.as_mut() {
                                    editor.add_brush_mask();
                                    cx.notify();
                                }
                            })),
                    ),
            );
        let note = |text: &'static str| {
            div()
                .px(px(slider_inset()))
                .py(px(space(1)))
                .text_size(px(NOTE_SIZE))
                .text_color(theme.ink_muted)
                .child(text)
        };
        let empty = state
            .mask_layers()
            .is_empty()
            .then(|| note("Add a linear, radial or brush mask to adjust part of the photo."));
        let controls =
            state.selected_mask().map(|(_, layer)| {
                let shape =
                    match group::leaf(&layer.mask, state.masks.component) {
                        Mask::Linear { .. } | Mask::Radial { .. } => state
                            .mask_value(Slide::Feather)
                            .map(|feather| self.mask_slider(Slide::Feather, feather, cx))
                            .into_iter()
                            .collect(),
                        Mask::Brush { .. } => self.brush_rows(cx),
                        _ => vec![note("This mask's shape was made in another Maple app.")
                            .into_any_element()],
                    };
                let invert = state
                    .mask_inverted()
                    .map(|inverted| self.mask_invert_row(inverted, cx));
                let composing = self.mask_group_rows(cx);
                let sliders = (0..LOCAL_CONTROLS.len()).filter_map(|index| {
                    let slide = Slide::Local(index);
                    Some(self.mask_slider(slide, state.mask_value(slide)?, cx))
                });
                div()
                    .mt(px(space(1)))
                    .border_t_1()
                    .border_color(theme.line)
                    .children(composing)
                    .children(shape)
                    .children(invert)
                    .children(sliders.collect::<Vec<_>>())
                    .children(self.mask_range_rows(layer.range.is_some(), cx))
            });
        Some(
            div()
                .id("editor-masks")
                .role(Role::Group)
                .aria_label("Mask")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pb(px(space(1)))
                .child(header)
                .children(self.mask_rows(cx))
                .children(empty)
                .children(controls),
        )
    }
}
