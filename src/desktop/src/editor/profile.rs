//! The Color group's Profile row, as the Mac's `ProfilePicker`: Auto fits the render to
//! the camera's own preview, Neutral leaves the AgX render as it is.
use gpui::{div, prelude::*, px, AnyElement, Context};
use raw_core::types::adjustment::{AdjustmentModel, Profile};

use super::{panel::slider_inset, Editor};
use crate::{app::Browser, theme::space};

const LABEL_SIZE: f32 = 12.0;
const PICKER_WIDTH: f32 = 148.0;

fn name(profile: Profile) -> &'static str {
    match profile {
        Profile::Auto => "Auto",
        Profile::Neutral => "Neutral",
    }
}

impl Editor {
    /// One undo step, like any other choice in the panel.
    pub fn set_profile(&mut self, profile: Profile) {
        let model = self.session().map(|session| AdjustmentModel {
            profile,
            ..session.document.model.clone()
        });
        if let Some(model) = model {
            self.replace_model(model);
        }
    }
}

impl Browser {
    pub(super) fn profile_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.editor.as_ref().filter(|it| it.white_balance_tools())?;
        let current = state.session()?.document.model.profile;
        let theme = &self.theme;
        let choices = [Profile::Auto, Profile::Neutral].map(|profile| {
            self.chip(
                format!("editor-profile-{}", name(profile)),
                name(profile),
                format!("{} profile", name(profile)),
                (profile == current, false),
                (theme.active, LABEL_SIZE),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.set_profile(profile);
                    cx.notify();
                }
            }))
        });
        Some(
            div()
                .id("editor-profile")
                .px(px(slider_inset()))
                .pb(px(space(1)))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(LABEL_SIZE))
                        .text_color(theme.ink_muted)
                        .child("Profile"),
                )
                .child(
                    div()
                        .w(px(PICKER_WIDTH))
                        .flex()
                        .gap(px(space(0)))
                        .children(choices),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing_a_profile_is_one_undo_step() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = super::super::curve::tests::editor(&folder);
        assert_eq!(
            editor.session().unwrap().document.model.profile,
            Profile::Auto
        );
        editor.set_profile(Profile::Neutral);
        assert_eq!(
            editor.session().unwrap().document.model.profile,
            Profile::Neutral
        );
        editor.set_profile(Profile::Neutral);
        assert!(editor.undo());
        assert!(!editor.can_undo());
        assert_eq!(
            editor.session().unwrap().document.model.profile,
            Profile::Auto
        );
    }
}
