//! Transit 2 colours, read from raw-core's single source.

#[allow(dead_code)]
mod transit_tokens {
    include!(concat!(env!("OUT_DIR"), "/transit_tokens.rs"));
}

use transit_tokens::{TransitTheme, TRANSIT_MARKER, TRANSIT_THEMES};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridColours {
    pub background: [f32; 4],
    pub placeholder: [f32; 4],
    pub failed: [f32; 4],
    pub selection: [f32; 4],
}

impl GridColours {
    /// Dark theme, as straight sRGB-encoded components.
    #[must_use]
    pub fn dark() -> Self {
        Self::theme(&TRANSIT_THEMES[0])
    }

    /// Light theme, as straight sRGB-encoded components.
    #[must_use]
    pub fn light() -> Self {
        Self::theme(&TRANSIT_THEMES[1])
    }

    fn theme(theme: &TransitTheme) -> Self {
        Self {
            background: hex(theme.base),
            placeholder: hex(theme.raised),
            failed: hex(theme.selected),
            selection: hex(TRANSIT_MARKER),
        }
    }

    /// The same colours decoded to linear light, for an sRGB render target.
    #[must_use]
    pub fn linear(self) -> Self {
        Self {
            background: linearize(self.background),
            placeholder: linearize(self.placeholder),
            failed: linearize(self.failed),
            selection: linearize(self.selection),
        }
    }
}

/// The dark theme as CSS custom properties, for a host page's own chrome.
#[must_use]
pub fn css_variables() -> String {
    let dark = &TRANSIT_THEMES[0];
    [
        ("base", dark.base),
        ("side", dark.side),
        ("raised", dark.raised),
        ("float", dark.float),
        ("line", dark.line),
        ("ink", dark.ink),
        ("button", dark.button),
        ("on-button", dark.on_button),
        ("marker", TRANSIT_MARKER),
    ]
    .iter()
    .map(|(name, value)| format!("--transit-{name}:{value};"))
    .collect()
}

fn hex(value: &str) -> [f32; 4] {
    let digits = value.trim_start_matches('#');
    let channel = |at: usize| {
        digits
            .get(at..at + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            .map_or(0.0, |byte| f32::from(byte) / 255.0)
    };
    [channel(0), channel(2), channel(4), 1.0]
}

fn linearize([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    let decode = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [decode(r), decode(g), decode(b), a]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_transit_hex() {
        assert_eq!(hex("#ff0080"), [1.0, 0.0, 128.0 / 255.0, 1.0]);
        let colours = GridColours::dark();
        assert!(colours.background[0] < 0.2);
    }

    #[test]
    fn each_theme_reads_its_own_colours() {
        assert_eq!(TRANSIT_THEMES[1].name, "light");
        let (dark, light) = (GridColours::dark(), GridColours::light());
        assert_eq!(light.background, hex(TRANSIT_THEMES[1].base));
        assert!(light.background[0] > 0.8);
        assert_ne!(light.placeholder, dark.placeholder);
        assert_eq!(light.selection, dark.selection);
    }
}
