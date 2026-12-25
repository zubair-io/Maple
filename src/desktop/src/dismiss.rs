//! Escape closes the innermost thing that is open, and only that.
use gpui::{Context, Window};

use crate::app::Browser;

impl Browser {
    pub(crate) fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.close_title_menu(cx)
            || self.stop_photo_naming(window, cx)
            || self.stop_photo_moving(window, cx)
            || self.stop_folder_moving(window, cx)
            || self.stop_batch_rename(window, cx)
            || self.stop_export(window, cx)
            || self.stop_pasting(window, cx)
            || self.stop_lens_import(cx)
            || self.stop_white_balance_pick(cx)
            || self.stop_trash_browser(cx)
            || self.stop_preferences(cx)
            || self.stop_keywords(window, cx)
            || self.stop_tagging(window, cx)
            || self.stop_search(window, cx)
            || self.stop_presets(window, cx)
            || self.stop_panorama(window, cx)
            || self.stop_inspecting(cx)
    }

    fn close_title_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.title_menu.take().is_some();
        if open {
            cx.notify();
        }
        open
    }
}
