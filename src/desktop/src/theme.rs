//! Transit 2 tokens from `raw_core::transit_tokens`, the single source every Maple shell reads.
use gpui::Hsla;
use raw_core::transit_tokens::{
    TransitTheme, TransitTypeRole, TRANSIT_EDITOR, TRANSIT_EDITOR_GLASS, TRANSIT_GRADE_ZONES,
    TRANSIT_HISTOGRAM, TRANSIT_HISTOGRAM_STRENGTH, TRANSIT_HSL_BANDS, TRANSIT_INK_STEPS,
    TRANSIT_MARKER, TRANSIT_OVER_PHOTO, TRANSIT_PANORAMA, TRANSIT_RADIUS, TRANSIT_SPACE,
    TRANSIT_THEMES, TRANSIT_TONE_CURVE, TRANSIT_TYPE,
};

/// Lato Light's file names no typographic family, so every text system files it as its
/// own family; asking "Lato" for weight 300 falls back to Regular.
pub(crate) const LIGHT_FAMILY: &str = "Lato Light";

pub struct Theme {
    pub base: Hsla,
    pub side: Hsla,
    pub raised: Hsla,
    pub photo: Hsla,
    pub selected: Hsla,
    pub line: Hsla,
    pub ink: Hsla,
    pub ink_muted: Hsla,
    pub active: Hsla,
    pub changed: Hsla,
    pub marker: Hsla,
    pub plate: Hsla,
    pub plate_edge: Hsla,
    pub plate_ink: Hsla,
    /// The Apple app's `surface_alt`: selected sidebar rows, idle chips and empty tiles.
    pub float: Hsla,
    pub button: Hsla,
    pub on_button: Hsla,
    pub done: Hsla,
    pub error_text: Hsla,
    pub star: Hsla,
    /// The Mac's unified toolbar, which runs on over the filter chips: ink at 8 % on base.
    pub bar: Hsla,
    /// The Mac toolbar's round glass buttons: ink at 12 % on base.
    pub glass: Hsla,
    /// The editor's floating panel and tool dock: base at the editor glass strength.
    pub editor_glass: Hsla,
    /// The histogram's red, green and blue curves.
    pub histogram: [Hsla; 3],
    /// The HSL mixer's band swatches, in the hsl stage's band order.
    pub hsl_bands: [Hsla; 8],
    /// The tonal zone weights strip's shadow, midtone and highlight colours, at full strength.
    pub grade_zones: [Hsla; 3],
    /// The tone curve's red, green and blue channel strokes; Luma takes `active`.
    pub tone_curve: [Hsla; 3],
}

/// A colour the Apple app reads from `raw_core::ui_tokens`, generated into its `UITokens`.
pub fn ui_token(name: &str) -> Hsla {
    raw_core::ui_tokens::COLOR_TOKENS
        .iter()
        .find(|token| token.name == name)
        .map_or(gpui::black(), |token| colour(token.value))
}

/// `#rrggbb` or `rgba(r, g, b, a)`, the two forms the Transit tokens use.
fn colour(token: &str) -> Hsla {
    if let Some(inner) = token
        .strip_prefix("rgba(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let parts: Vec<f32> = inner
            .split(',')
            .filter_map(|part| part.trim().parse().ok())
            .collect();
        if let [red, green, blue, alpha] = parts[..] {
            return gpui::Rgba {
                r: red / 255.0,
                g: green / 255.0,
                b: blue / 255.0,
                a: alpha,
            }
            .into();
        }
    }
    let value = u32::from_str_radix(token.trim_start_matches('#'), 16).unwrap_or(0xff00ff);
    gpui::rgb(value).into()
}

fn over_photo(name: &str) -> Hsla {
    TRANSIT_OVER_PHOTO
        .iter()
        .find(|(token, _)| *token == name)
        .map_or(gpui::black(), |(_, value)| colour(value))
}

fn dark() -> &'static TransitTheme {
    TRANSIT_THEMES
        .iter()
        .find(|theme| theme.name == "dark")
        .unwrap_or(&TRANSIT_THEMES[0])
}

impl Theme {
    pub fn dark() -> Self {
        let tokens = dark();
        let ink = colour(tokens.ink);
        Self {
            base: colour(tokens.base),
            side: colour(tokens.side),
            raised: colour(tokens.raised),
            photo: colour(tokens.photo),
            selected: colour(tokens.selected),
            line: colour(tokens.line),
            ink,
            ink_muted: ink.opacity(ink_step("ink_3")),
            active: colour(tokens.active),
            changed: colour(tokens.changed),
            marker: colour(TRANSIT_MARKER),
            plate: over_photo("plate"),
            plate_edge: over_photo("edge"),
            plate_ink: over_photo("ink"),
            float: colour(tokens.float),
            button: colour(tokens.button),
            on_button: colour(tokens.on_button),
            done: colour(tokens.done),
            error_text: ui_token("error_text"),
            star: ui_token("star"),
            bar: mix(colour(tokens.base), ink, 0.08),
            glass: mix(colour(tokens.base), ink, 0.12),
            editor_glass: colour(tokens.base).opacity(TRANSIT_EDITOR_GLASS as f32),
            histogram: ["red", "green", "blue"].map(|name| {
                TRANSIT_HISTOGRAM
                    .iter()
                    .find(|(token, _)| *token == name)
                    .map_or(gpui::black(), |(_, value)| colour(value))
                    .opacity(TRANSIT_HISTOGRAM_STRENGTH as f32)
            }),
            hsl_bands: std::array::from_fn(|band| colour(TRANSIT_HSL_BANDS[band].1)),
            grade_zones: std::array::from_fn(|zone| colour(TRANSIT_GRADE_ZONES[zone].1)),
            tone_curve: std::array::from_fn(|channel| colour(TRANSIT_TONE_CURVE[channel].1)),
        }
    }
}

/// `top` laid over `under` at `amount` opacity, flattened to one opaque colour.
fn mix(under: Hsla, top: Hsla, amount: f32) -> Hsla {
    let (under, top) = (under.to_rgb(), top.to_rgb());
    let blend = |a: f32, b: f32| a + (b - a) * amount;
    gpui::Rgba {
        r: blend(under.r, top.r),
        g: blend(under.g, top.g),
        b: blend(under.b, top.b),
        a: 1.0,
    }
    .into()
}

pub fn space(step: usize) -> f32 {
    f32::from(TRANSIT_SPACE[step.min(TRANSIT_SPACE.len() - 1)])
}

/// A corner radius the Apple app reads from `raw_core::ui_tokens`, such as its chips' `sm`.
pub fn ui_radius(name: &str) -> f32 {
    raw_core::ui_tokens::RADIUS_TOKENS
        .iter()
        .find(|token| token.name == name)
        .map_or(0.0, |token| token.px as f32)
}

pub fn type_role(name: &str) -> &'static TransitTypeRole {
    TRANSIT_TYPE
        .iter()
        .find(|role| role.name == name)
        .unwrap_or(&TRANSIT_TYPE[0])
}

pub fn radius(name: &str) -> f32 {
    TRANSIT_RADIUS
        .iter()
        .find(|(token, _)| *token == name)
        .map_or(0.0, |(_, value)| f32::from(*value))
}

pub(crate) fn ink_step(name: &str) -> f32 {
    TRANSIT_INK_STEPS
        .iter()
        .find(|(token, _)| *token == name)
        .map_or(1.0, |(_, strength)| *strength as f32)
}

pub fn panorama(name: &str) -> f32 {
    TRANSIT_PANORAMA
        .iter()
        .find(|(token, _)| *token == name)
        .map_or(0.0, |(_, value)| f32::from(*value))
}

pub fn editor(name: &str) -> f32 {
    TRANSIT_EDITOR
        .iter()
        .find(|(token, _)| *token == name)
        .map_or(0.0, |(_, value)| f32::from(*value))
}

#[cfg(test)]
mod tests {
    use super::colour;

    #[test]
    fn reads_hex_and_rgba_tokens() {
        let plate = colour("rgba(0, 0, 0, 0.6)");
        assert!((plate.a - 0.6).abs() < 1e-6);
        assert_eq!(plate.l, 0.0);
        let ink = colour("#ffffff");
        assert_eq!((ink.l, ink.a), (1.0, 1.0));
    }

    #[test]
    fn the_apple_apps_extra_colours_resolve() {
        let theme = super::Theme::dark();
        assert!(theme.star.a == 1.0 && theme.star.l > 0.0);
        assert!(theme.error_text.a == 1.0 && theme.error_text.l > 0.0);
    }

    #[test]
    fn the_editor_chrome_sizes_resolve() {
        assert_eq!(super::editor("panel_width"), 320.0);
        assert_eq!(super::editor("dock_width"), 64.0);
        assert!(super::Theme::dark().editor_glass.a < 1.0);
    }
}
