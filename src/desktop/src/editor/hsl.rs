//! The Color group's HSL mixer, as the Mac's EditorHslMixer: a row of band swatches in
//! the hsl stage's band order, the chosen band named on the right and a dot under each
//! band with edits, then that band's Hue, Saturation and Luminance sliders.
use gpui::{accesskit::Role, div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use maple_sidecar::controls::HSL_BANDS;

use crate::{app::Browser, theme::space};

const SWATCH: f32 = 18.0;
const DOT: f32 = 3.0;
/// The Mac's chip spacing; no Transit space step has this value.
const CHIP_GAP: f32 = 6.0;

impl Browser {
    pub(super) fn hsl_section(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.editor.as_ref()?;
        let theme = &self.theme;
        let band = editor.hsl_band.min(HSL_BANDS.len() - 1);
        let (label, controls) = HSL_BANDS[band];
        let chips = HSL_BANDS
            .iter()
            .zip(&theme.hsl_bands)
            .enumerate()
            .map(|(index, ((name, controls), swatch))| {
                let selected = index == band;
                let edited = controls.iter().any(|&control| {
                    editor
                        .value(control)
                        .is_some_and(|value| value != control.spec().default_f32)
                });
                div()
                    .id(SharedString::from(format!(
                        "editor-hsl-band-{}",
                        name.to_lowercase()
                    )))
                    .role(Role::Tab)
                    .aria_label(*name)
                    .aria_selected(selected)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(DOT))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.hsl_band = index;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .size(px(SWATCH))
                            .rounded_full()
                            .bg(*swatch)
                            .border(px(if selected { 2.0 } else { 0.5 }))
                            .border_color(if selected { theme.active } else { theme.line }),
                    )
                    .child(
                        div()
                            .size(px(DOT))
                            .rounded_full()
                            .when(edited, |dot| dot.bg(theme.active)),
                    )
            })
            .collect::<Vec<_>>();
        let header = div()
            .min_h(px(f32::from(raw_core::transit_tokens::TRANSIT_TARGET)))
            .flex()
            .items_center()
            .text_size(px(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.ink_muted)
            .child("HSL");
        let bands = div()
            .id("editor-hsl-bands")
            .role(Role::TabList)
            .aria_label("HSL band")
            .flex()
            .items_start()
            .gap(px(CHIP_GAP))
            .children(chips)
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(9.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.ink_muted)
                    .child(label.to_uppercase()),
            );
        Some(
            div()
                .id("editor-hsl")
                .role(Role::Group)
                .aria_label("HSL")
                .child(
                    div()
                        .px(px(super::panel::slider_inset()))
                        .pb(px(space(1)))
                        .child(header)
                        .child(bands),
                )
                .children(controls.map(|control| {
                    self.slider(control, format!("{label} {}", control.label()).into(), cx)
                }))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use maple_sidecar::controls::{Control, Group, HSL_BANDS};
    use raw_core::transit_tokens::TRANSIT_HSL_BANDS;

    #[test]
    fn each_band_has_a_swatch_named_for_it() {
        assert_eq!(TRANSIT_HSL_BANDS.len(), HSL_BANDS.len());
        for ((token, _), (label, controls)) in TRANSIT_HSL_BANDS.iter().zip(HSL_BANDS) {
            assert_eq!(*token, label.to_lowercase());
            assert_eq!(
                controls.map(Control::label),
                ["Hue", "Saturation", "Luminance"]
            );
        }
    }

    #[test]
    fn the_color_group_counts_its_hsl_edits() {
        assert!(super::super::in_group(Control::HueRed, Group::Color));
        assert!(!super::super::in_group(Control::HueRed, Group::Light));
        assert!(super::super::in_group(Control::Vibrance, Group::Color));
    }
}
