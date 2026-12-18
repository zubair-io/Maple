//! The Detail group's Demosaic row, as the Mac's `DemosaicAccessoryRow`: the kernel a Bayer
//! RAW is rebuilt with at 100% and on export. The fitted frame does not change with it.
use gpui::{div, prelude::*, px, AnyElement, Context, MouseButton, MouseDownEvent, Role};
use raw_core::types::adjustment::{AdjustmentModel, DemosaicChoice};

use super::{panel::slider_inset, Editor};
use crate::{app::Browser, icons::icon, overlays, theme::space};

const LABEL_SIZE: f32 = 12.0;
const NOTE_SIZE: f32 = 11.0;

const CHOICES: [DemosaicChoice; 6] = [
    DemosaicChoice::Auto,
    DemosaicChoice::DualAmaze,
    DemosaicChoice::DualRcd,
    DemosaicChoice::Amaze,
    DemosaicChoice::Rcd,
    DemosaicChoice::Lmmse,
];

fn name(choice: DemosaicChoice) -> &'static str {
    match choice {
        DemosaicChoice::Auto => "Automatic",
        DemosaicChoice::DualAmaze => "Detail + smooth (AMaZE)",
        DemosaicChoice::DualRcd => "Faster detail + smooth (RCD)",
        DemosaicChoice::Amaze => "Maximum detail (AMaZE)",
        DemosaicChoice::Rcd => "Balanced (RCD)",
        DemosaicChoice::Lmmse => "High ISO (LMMSE)",
    }
}

impl Editor {
    fn bayer(&self) -> bool {
        self.session()
            .and_then(|session| session.source.raw.as_ref())
            .is_some_and(|raw| raw.cfa.is_bayer_2x2())
    }

    /// One undo step, like any other choice in the panel.
    pub fn set_demosaic(&mut self, demosaic: DemosaicChoice) {
        let model = self.session().map(|session| AdjustmentModel {
            demosaic,
            ..session.document.model.clone()
        });
        if let Some(model) = model {
            self.replace_model(model);
        }
    }
}

impl Browser {
    pub(super) fn demosaic_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.editor.as_ref().filter(|it| it.bayer())?;
        let current = state.session()?.document.model.demosaic;
        let theme = &self.theme;
        let picker = div()
            .id("editor-demosaic")
            .role(Role::Button)
            .aria_label("Demosaic kernel")
            .px(px(space(1)))
            .flex()
            .items_center()
            .gap(px(space(0) + 4.0))
            .rounded(px(crate::theme::radius("control")))
            .text_size(px(LABEL_SIZE))
            .cursor_pointer()
            .hover(|style| style.bg(theme.line))
            .child(name(current))
            .child(icon("expand_more", 14.0, theme.ink_muted))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.picker.demosaic_menu = Some(event.position);
                        cx.notify();
                    }
                }),
            );
        Some(
            div()
                .px(px(slider_inset()))
                .pb(px(space(1)))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(LABEL_SIZE))
                                .text_color(theme.ink_muted)
                                .child("Demosaic"),
                        )
                        .child(picker),
                )
                .child(
                    div()
                        .text_size(px(NOTE_SIZE))
                        .text_color(theme.ink_muted)
                        .child("Applies at 100% and on export."),
                )
                .into_any_element(),
        )
    }

    pub(super) fn demosaic_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let position = self.editor.as_ref()?.picker.demosaic_menu?;
        let items = CHOICES
            .into_iter()
            .map(|choice| {
                let chosen: overlays::Chosen = Box::new(cx.listener(move |this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.picker.demosaic_menu = None;
                        editor.set_demosaic(choice);
                    }
                    cx.notify();
                }));
                (name(choice), chosen)
            })
            .collect();
        Some(
            overlays::menu(
                "editor-demosaic-menu",
                "Demosaic kernel",
                position,
                &self.theme,
                items,
                cx.listener(|this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.picker.demosaic_menu = None;
                    }
                    cx.notify();
                }),
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing_a_kernel_is_one_undo_step() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = super::super::curve::tests::editor(&folder);
        editor.set_demosaic(DemosaicChoice::Rcd);
        editor.set_demosaic(DemosaicChoice::Rcd);
        assert_eq!(
            editor.session().unwrap().document.model.demosaic,
            DemosaicChoice::Rcd
        );
        assert!(editor.undo());
        assert!(!editor.can_undo());
        assert_eq!(
            editor.session().unwrap().document.model.demosaic,
            DemosaicChoice::Auto
        );
    }
}
