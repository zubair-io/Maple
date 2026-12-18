//! The editor's More menu, in the order of the Airport design: compare, redo, presets,
//! photo info, export and scopes, then the zoom commands, then Reset All.
use gpui::{div, prelude::*, px, AnyElement, Context};

use crate::{app::Browser, commands::MenuName, theme::space};

impl Browser {
    pub(crate) fn editor_more_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(state) = self.editor.as_ref() else {
            return Vec::new();
        };
        let rule = || {
            div()
                .my(px(space(0)))
                .h(px(1.0))
                .bg(self.theme.line)
                .into_any_element()
        };
        let scopes = if state.scopes_open {
            "Hide Scopes"
        } else {
            "Show Scopes"
        };
        [
            self.menu_row(
                "Compare with Original",
                "B",
                Some(state.showing_original()),
                cx,
                |this, _, cx| {
                    this.compare(true, cx);
                    this.compare(false, cx);
                },
            ),
            self.menu_row("Redo", "", None, cx, |this, _, cx| this.redo_edit(cx)),
            self.menu_row("Presets\u{2026}", "", None, cx, |this, window, cx| {
                this.show_presets(window, cx)
            }),
            self.menu_row(
                "Photo Info",
                "",
                Some(self.viewer.info_open),
                cx,
                |this, _, cx| this.toggle_info(cx),
            ),
            self.menu_row("Share / Export\u{2026}", "", None, cx, |this, _, cx| {
                this.export_edited(cx)
            }),
            self.menu_row(scopes, "", None, cx, |this, _, _| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.toggle_scopes();
                }
            }),
            rule(),
        ]
        .into_iter()
        .chain(self.more_rows(&[MenuName::Zoom], cx))
        .chain([
            rule(),
            self.menu_row("Reset All", "", None, cx, |this, _, _| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.reset_all();
                }
            }),
        ])
        .collect()
    }
}
