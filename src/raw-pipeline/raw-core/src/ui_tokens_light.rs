//! Light values for the UI colour tokens in `crate::ui_tokens`.

/// The light value of each colour in `crate::ui_tokens::COLOR_TOKENS`, for apps that follow
/// the device's appearance. The pairs match Just Maple's web light mode, so
/// a screen looks the same in the browser and on Apple; the photo canvas and
/// rating stars keep their dark value.
pub const LIGHT_COLOR_TOKENS: &[(&str, &str)] = &[
    ("bg", "#ececec"),
    ("surface", "#f6f6f6"),
    ("surface_alt", "#e4e4e4"),
    ("surface_hover", "#f0d9d3"),
    ("sidebar", "#e4e4e4"),
    ("input_bg", "#ececec"),
    ("image_canvas", "#141210"),
    ("text_main", "#141414"),
    ("text_muted", "rgba(20, 20, 20, 0.76)"),
    ("border", "#d2d2d2"),
    ("border_hi", "rgba(20, 20, 20, 0.64)"),
    ("primary", "#c4493a"),
    ("primary_dim", "#f0d9d3"),
    ("warn", "#8a5a12"),
    ("bg_hover", "#f6f6f6"),
    ("bg_active", "#f0d9d3"),
    ("success_bg", "rgba(39, 107, 68, 0.12)"),
    ("success_text", "#276b44"),
    ("error_bg", "rgba(168, 54, 31, 0.1)"),
    ("error_text", "#a8361f"),
    ("star", "#ef9f27"),
];

/// The light value of a `COLOR_TOKENS` entry, by name.
pub fn light_value(name: &str) -> Option<&'static str> {
    LIGHT_COLOR_TOKENS
        .iter()
        .find(|(token, _)| *token == name)
        .map(|(_, value)| *value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_tokens::COLOR_TOKENS;

    fn dark_value(name: &str) -> &'static str {
        COLOR_TOKENS
            .iter()
            .find(|t| t.name == name)
            .map(|t| t.value)
            .unwrap_or_else(|| panic!("no colour token `{name}`"))
    }

    #[test]
    fn every_colour_has_one_light_value_in_the_same_order() {
        let names: Vec<&str> = COLOR_TOKENS.iter().map(|t| t.name).collect();
        let light: Vec<&str> = LIGHT_COLOR_TOKENS.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, light);
    }

    #[test]
    fn light_colours_follow_the_airport_light_theme() {
        let light = &crate::airport_tokens::AIRPORT_THEMES[1];
        assert_eq!(light.name, "light");
        let pairs = [
            ("bg", light.base),
            ("input_bg", light.base),
            ("surface", light.raised),
            ("surface_alt", light.side),
            ("sidebar", light.side),
            ("surface_hover", light.selected),
            ("primary_dim", light.selected),
            ("bg_hover", light.raised),
            ("bg_active", light.selected),
            ("text_main", light.ink),
            ("border", light.line),
            ("primary", crate::airport_tokens::AIRPORT_MARKER),
            ("warn", light.changed),
            ("success_text", light.done),
            ("error_text", light.active),
        ];
        for (name, expected) in pairs {
            assert_eq!(light_value(name), Some(expected), "{name}");
        }
        assert_eq!(
            light_value("image_canvas"),
            Some(dark_value("image_canvas"))
        );
        assert_eq!(light_value("star"), Some(dark_value("star")));
    }
}
