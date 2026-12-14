//! Airport 2 tokens from `raw_core::airport_tokens`, the single source every Maple shell reads.
use gpui::Hsla;
use raw_core::airport_tokens::{
    AirportTheme, AIRPORT_INK_STEPS, AIRPORT_PANORAMA, AIRPORT_RADIUS, AIRPORT_SPACE,
    AIRPORT_THEMES,
};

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
}

fn colour(hex: &str) -> Hsla {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xff00ff);
    gpui::rgb(value).into()
}

fn dark() -> &'static AirportTheme {
    AIRPORT_THEMES
        .iter()
        .find(|theme| theme.name == "dark")
        .unwrap_or(&AIRPORT_THEMES[0])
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
        }
    }
}

pub fn space(step: usize) -> f32 {
    f32::from(AIRPORT_SPACE[step.min(AIRPORT_SPACE.len() - 1)])
}

pub fn radius(name: &str) -> f32 {
    AIRPORT_RADIUS
        .iter()
        .find(|(token, _)| *token == name)
        .map_or(0.0, |(_, value)| f32::from(*value))
}

fn ink_step(name: &str) -> f32 {
    AIRPORT_INK_STEPS
        .iter()
        .find(|(token, _)| *token == name)
        .map_or(1.0, |(_, strength)| *strength as f32)
}

pub fn panorama(name: &str) -> f32 {
    AIRPORT_PANORAMA
        .iter()
        .find(|(token, _)| *token == name)
        .map_or(0.0, |(_, value)| f32::from(*value))
}
