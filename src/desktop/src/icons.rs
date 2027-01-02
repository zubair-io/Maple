//! Material Symbols Rounded outlines, the icon set the Apple app's MuiIcon draws,
//! written to `assets/icons` by `scripts/material-icons.py` and compiled in. The last five
//! are Transit's own editor glyphs, the shapes in `maple-ui`'s icon registry.
use std::borrow::Cow;

use gpui::{prelude::*, px, svg, AssetSource, Hsla, SharedString, Svg};

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[
            $((concat!("icons/", $name, ".svg"), include_bytes!(concat!("../assets/icons/", $name, ".svg")))),*
        ];
    };
}

icons!(
    "add",
    "grid_view",
    "more_horiz",
    "flag",
    "block",
    "tune",
    "check",
    "check_box",
    "check_circle_filled",
    "chevron_right",
    "collapse_all",
    "expand_all",
    "expand_more",
    "folder",
    "panorama_horizontal",
    "photo",
    "photo_library",
    "radio_button_unchecked",
    "side_navigation",
    "dock_to_left",
    "warning",
    "close",
    "chevron_left",
    "info",
    "list",
    "movie",
    "flag_filled",
    "star",
    "star_filled",
    "minimize",
    "crop_square",
    "filter_none",
    "edit",
    "light_mode",
    "palette",
    "auto_awesome",
    "camera",
    "rotate_left",
    "undo",
    "redo",
    "auto_fix_high",
    "crop",
    "straighten",
    "delete",
    "contrast",
    "ios_share",
    "colorize",
    "search",
    "style",
    "photo_camera",
    "gradient",
    "healing",
    "check_circle",
    "spark",
    "crosshair",
    "auto_wand",
    "undo_loop",
    "droplet",
);

pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

/// MuiIcon's sizes: xs 14, sm 16, md 24, lg 30, xl 36.
pub fn icon(name: &'static str, size: f32, colour: Hsla) -> Svg {
    svg()
        .path(SharedString::from(format!("icons/{name}.svg")))
        .size(px(size))
        .flex_none()
        .text_color(colour)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_loads_and_unknown_paths_do_not() {
        for (name, _) in ICONS {
            let bytes = Icons.load(name).unwrap().expect(name);
            assert!(bytes.starts_with(b"<svg"), "{name}");
        }
        assert!(Icons.load("icons/missing.svg").unwrap().is_none());
    }
}
