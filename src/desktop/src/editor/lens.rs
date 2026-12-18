//! The Lens group: the corrections a DNG carries in its `OpcodeList3`, or a lens profile's,
//! switched as a whole and scaled per family. Shown only for a photo that has either.
use gpui::{div, prelude::*, px, AnyElement, Context};
use maple_sidecar::controls::Control;
use raw_core::types::adjustment::{AdjustmentModel, LensProfileEnable};

use super::{panel::slider_inset, Editor, Session};
use crate::{app::Browser, theme::space};

const LABEL_SIZE: f32 = 12.0;
const PICKER_WIDTH: f32 = 148.0;

/// Whether `control` scales anything: the switch is on and the photo, or its lens profile,
/// carries that family.
pub(super) fn scales(session: &Session, control: Control) -> bool {
    let model = &session.document.model;
    let carried = session.source.raw.as_ref().is_some_and(|raw| {
        if raw.opcode_list3.is_none() {
            return session.lenses.corrects(raw, model, control);
        }
        match control {
            Control::LensDistortion => !raw.lens_correction_distortion_inert(),
            Control::LensChromaticAberration => !raw.lens_correction_ca_inert(),
            _ => raw.has_lens_corrections(),
        }
    });
    model.lens_profile_enable == LensProfileEnable::On && carried
}

impl Editor {
    pub fn lens_corrections(&self) -> bool {
        self.session().is_some_and(|session| {
            let embedded = session.source.raw.as_ref();
            embedded.is_some_and(|raw| raw.has_lens_corrections())
                || session.lenses.offered(&session.document.model)
        })
    }

    /// One undo step, like any other choice in the panel.
    pub fn set_lens_corrections(&mut self, lens_profile_enable: LensProfileEnable) {
        let model = self.session().map(|session| AdjustmentModel {
            lens_profile_enable,
            ..session.document.model.clone()
        });
        if let Some(model) = model {
            self.replace_model(model);
        }
    }
}

impl Browser {
    pub(super) fn lens_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.editor.as_ref().filter(|it| it.lens_corrections())?;
        let current = state.session()?.document.model.lens_profile_enable;
        let theme = &self.theme;
        let choices = [
            (LensProfileEnable::On, "On"),
            (LensProfileEnable::Off, "Off"),
        ]
        .map(|(choice, name)| {
            self.chip(
                format!("editor-lens-{name}"),
                name,
                format!("Lens corrections {name}"),
                (choice == current, false),
                (theme.active, LABEL_SIZE),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.set_lens_corrections(choice);
                    cx.notify();
                }
            }))
        });
        let switch = div()
            .id("editor-lens")
            .px(px(slider_inset()))
            .pb(px(space(1)))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(LABEL_SIZE))
                    .text_color(theme.ink_muted)
                    .child("Lens corrections"),
            )
            .child(
                div()
                    .w(px(PICKER_WIDTH))
                    .flex()
                    .gap(px(space(0)))
                    .children(choices),
            );
        Some(
            div()
                .flex()
                .flex_col()
                .child(switch)
                .children(self.lens_profile_row(cx))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_without_embedded_corrections_has_no_lens_group() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = super::super::curve::tests::editor(&folder);
        assert!(!editor.lens_corrections());
        assert!(!editor.enabled(Control::LensVignetting));
        editor.set_lens_corrections(LensProfileEnable::Off);
        assert_eq!(
            editor.session().unwrap().document.model.lens_profile_enable,
            LensProfileEnable::Off
        );
        assert!(editor.undo());
        assert!(!editor.can_undo());
    }
}
