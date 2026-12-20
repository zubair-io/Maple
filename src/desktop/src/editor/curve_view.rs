//! The Light group's Tone Curve section, as the Mac's ToneCurveSection: the Scene or
//! Display family, the Scene curves' mode, the channel chips with Reset curve, the plot,
//! the selected point's readout, then for Scene curves the split bar and the four
//! parametric region sliders.
use std::sync::Arc;

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, Div, FontFeatures, FontWeight, Hsla,
    SharedString, Stateful,
};
use maple_sidecar::controls::{Control, PARAMETRIC_REGIONS};
use raw_core::types::adjustment::{ToneCurveMode, ToneCurvePoint};

use super::{
    curve::{is_edited, Family, CHANNELS},
    curve_edit,
    panel::{slider_inset, track_width},
};
use crate::{
    app::Browser,
    theme::{space, ui_radius},
};

const DOT: f32 = 3.0;
/// The Mac's selected-chip fill: the accent at 0x28 of 0xff.
const SELECTED_FILL: f32 = 40.0 / 255.0;
/// The Mac's chip label size, and its smaller size for the mode and the readouts.
const CHIP_TEXT: f32 = 10.0;
const SMALL_TEXT: f32 = 9.0;

pub(super) fn small_text(colour: Hsla) -> Div {
    div().text_size(px(SMALL_TEXT)).text_color(colour)
}

/// Small text with figures of one width, as the Mac's `monospacedDigit` readouts.
pub(super) fn figures(colour: Hsla) -> Div {
    small_text(colour).font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
}

/// The Mac's identifier for a parametric region slider.
pub(super) fn region_slider_id(control: Control) -> Option<&'static str> {
    match control {
        Control::ParametricHighlights => Some("editor-tone-curve-highlights"),
        Control::ParametricLights => Some("editor-tone-curve-lights"),
        Control::ParametricDarks => Some("editor-tone-curve-darks"),
        Control::ParametricShadows => Some("editor-tone-curve-shadows"),
        _ => None,
    }
}

impl Browser {
    pub(super) fn curve_section(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.editor.as_ref()?;
        let theme = &self.theme;
        let family = editor.curve.family;
        let header = div()
            .min_h(px(f32::from(raw_core::transit_tokens::TRANSIT_TARGET)))
            .flex()
            .items_center()
            .text_size(px(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.ink_muted)
            .child("Tone Curve");
        let families = [Family::Scene, Family::Display].map(|choice| {
            self.chip(
                format!("editor-tone-curve-family-{}", choice.id()),
                choice.label(),
                format!("{} tone curves", choice.label()),
                (choice == family, false),
                (theme.active, CHIP_TEXT),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.show_curve(choice, super::curve::Channel::Luma);
                    cx.notify();
                }
            }))
        });
        let body = div()
            .px(px(slider_inset()))
            .flex()
            .flex_col()
            .gap(px(space(2)))
            .child(header)
            .child(row().children(families))
            .when(family == Family::Scene, |body| {
                body.child(self.mode_row(cx))
            })
            .child(self.channel_row(cx))
            .children(self.curve_plot(track_width(), cx))
            .children(self.knot_readout(cx))
            .when(family == Family::Scene, |body| {
                body.child(self.split_bar(cx))
            });
        Some(
            div()
                .id("editor-tone-curve-section")
                .role(Role::Group)
                .aria_label("Tone Curve")
                .pt(px(space(2)))
                .child(body)
                .when(family == Family::Scene, |section| {
                    section.children(
                        PARAMETRIC_REGIONS
                            .map(|control| self.slider(control, control.label().into(), cx)),
                    )
                })
                .into_any_element(),
        )
    }

    /// A family, mode or channel chip; `(selected, edited)` set its ring and its dot,
    /// `(tint, size)` its selected colour and its label size.
    pub(super) fn chip(
        &self,
        id: String,
        label: &'static str,
        name: String,
        (selected, edited): (bool, bool),
        (tint, size): (Hsla, f32),
    ) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(SharedString::from(id))
            .role(Role::Tab)
            .aria_label(SharedString::from(name))
            .aria_selected(selected)
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(DOT))
            .cursor_pointer()
            .child(
                div()
                    .w_full()
                    .py(px(DOT))
                    .flex()
                    .justify_center()
                    .rounded(px(ui_radius("sm")))
                    .border(px(0.5))
                    .text_size(px(size))
                    .when(selected, |chip| {
                        chip.font_weight(FontWeight::SEMIBOLD)
                            .text_color(tint)
                            .bg(theme.active.opacity(SELECTED_FILL))
                            .border_color(tint)
                    })
                    .when(!selected, |chip| {
                        chip.text_color(theme.ink_muted)
                            .border_color(gpui::transparent_black())
                    })
                    .child(label),
            )
            .child(
                div()
                    .size(px(DOT))
                    .rounded_full()
                    .when(edited, |dot| dot.bg(tint)),
            )
    }

    fn mode_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let current = self
            .editor
            .as_ref()
            .and_then(|editor| editor.session())
            .map(|session| session.document.model.tone_curve_mode)
            .unwrap_or_default();
        let modes = [
            (ToneCurveMode::PerChannel, "PerChannel", "Per-Channel"),
            (
                ToneCurveMode::RatioPreserving,
                "RatioPreserving",
                "Ratio-Preserving",
            ),
        ]
        .map(|(mode, id, label)| {
            self.chip(
                format!("editor-tone-curve-mode-{id}"),
                label,
                format!("{label} tone curve mode"),
                (mode == current, false),
                (theme.active, SMALL_TEXT),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.set_curve_mode(mode);
                    cx.notify();
                }
            }))
        });
        row()
            .child(small_text(theme.ink_muted).flex_1().child("Mode"))
            .children(modes)
    }

    fn channel_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let Some((editor, session)) = self
            .editor
            .as_ref()
            .and_then(|editor| Some((editor, editor.session()?)))
        else {
            return row();
        };
        let family = editor.curve.family;
        let shown = editor.curve.channel;
        let chips = CHANNELS.map(|channel| {
            let label = channel.label(family);
            let edited = is_edited(&session.document.model, family, channel);
            self.chip(
                format!("editor-tone-curve-channel-{}", label.to_lowercase()),
                label,
                format!("{label} tone curve"),
                (channel == shown, edited),
                (self.curve_stroke(channel), CHIP_TEXT),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.show_curve(family, channel);
                    cx.notify();
                }
            }))
        });
        let identity = !is_edited(&session.document.model, family, shown);
        let reset = div()
            .id("editor-tone-curve-reset")
            .role(Role::Button)
            .aria_label(SharedString::from(format!(
                "Reset {} curve",
                shown.label(family)
            )))
            .when(identity, |reset| {
                reset
                    .aria_description("The curve is already straight")
                    .opacity(0.4)
            })
            .when(!identity, |reset| {
                reset
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.reset_curve();
                            cx.notify();
                        }
                    }))
            })
            .child(small_text(theme.ink_muted).child("Reset curve"));
        row()
            .children(chips)
            .child(div().w(px(space(1))))
            .child(reset)
    }

    fn knot_readout(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let editor = self.editor.as_ref()?;
        let points = editor.curve_points();
        let index = editor.curve.selected?;
        let (x, y): ToneCurvePoint = *curve_edit::materialize(&points).get(index)?;
        let theme = &self.theme;
        let delete = (!curve_edit::is_endpoint(&points, index)).then(|| {
            div()
                .id("editor-tone-curve-delete-knot")
                .role(Role::Button)
                .aria_label("Delete selected curve point")
                .cursor_pointer()
                .child(small_text(theme.active).child("Delete point"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.delete_curve_point(index);
                        cx.notify();
                    }
                }))
        });
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    figures(theme.ink_muted)
                        .id("editor-tone-curve-knot-readout")
                        .role(Role::Label)
                        .child(readout(x, y)),
                )
                .children(delete),
        )
    }
}

fn row() -> Div {
    div().flex().items_start().gap(px(4.0))
}

/// The selected point as the Mac reads it out: whole percents, halves rounded away
/// from zero.
fn readout(x: f32, y: f32) -> String {
    format!(
        "In {:.0}% · Out {:.0}%",
        (x * 100.0).round(),
        (y * 100.0).round()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_readout_rounds_halves_away_from_zero() {
        assert_eq!(readout(0.125, 0.625), "In 13% · Out 63%");
        assert_eq!(readout(0.0, 1.0), "In 0% · Out 100%");
    }

    #[test]
    fn region_sliders_carry_the_macs_identifiers() {
        assert_eq!(
            PARAMETRIC_REGIONS.map(|control| region_slider_id(control).unwrap_or_default()),
            [
                "editor-tone-curve-highlights",
                "editor-tone-curve-lights",
                "editor-tone-curve-darks",
                "editor-tone-curve-shadows",
            ]
        );
        assert_eq!(region_slider_id(Control::Exposure), None);
    }
}
