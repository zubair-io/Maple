//! Canonical UI design tokens (colors + motion) shared across the Swift
//! shell, the Angular shell, and any future surface.
//!
//! Ticket #606 (KTLO). Before this lived as three hand-mirrored files —
//! `src/apple/Packages/MapleEditorUI/Sources/MapleTheme/DesignTokens.swift`,
//! `src/web/projects/maple-ui/src/lib/tokens.{ts,scss}` (with `motion.{ts,scss}`
//! adjuncts from S0a / #581) — which silently drifted whenever someone
//! added a token to only one platform. The constants here are the single
//! source of truth; `tools/codegen.sh` emits per-platform files under
//! each project's `Generated/` directory.
//!
//! Scope: hex color strings (lowercase, leading `#`), CSS rgba strings,
//! integer milliseconds, and CSS easing-function strings. Pure values —
//! no SwiftUI / CSS types here. Consumers wrap them at call sites
//! (`Color(hex:)` in Swift, `var(--color-...)` in SCSS, the `MapleMotion`
//! object shape in TS).
//!
//! Out of scope: typography (depends on bundled fonts referenced by
//! family name; not currently drift-prone) and spacing (Apple-only
//! today; web uses Tailwind utility classes). These can join later
//! without breaking the existing shape — see ticket #606 description.

// -------------------------------------------------------------------------
// Colors
// -------------------------------------------------------------------------
//
// Every colour with an Airport counterpart takes the Airport dark theme's
// value (`crate::airport_tokens`), so the Maple UI components wear Airport
// without each call site moving; `colours_follow_the_airport_dark_theme`
// pins the pairs.

/// A single UI color token. `value` is the literal string emitted to all
/// three targets (hex like `#1c1917` or `rgba(...)` — CSS understands both,
/// and Swift's `Color(hex:)` is taught to strip a leading `#`).
pub struct ColorToken {
    /// snake_case key. Mapped to camelCase in Swift/TS, kebab-case in SCSS.
    pub name: &'static str,
    pub value: &'static str,
    pub doc: &'static str,
}

/// Every color the shells reference. Order is the canonical render order —
/// generated files keep this ordering for reviewability.
pub const COLOR_TOKENS: &[ColorToken] = &[
    // --- Surfaces ---
    ColorToken {
        name: "bg",
        value: "#1c1917",
        doc: "Window / app background.",
    },
    ColorToken {
        name: "surface",
        value: "#262524",
        doc: "Default panel surface.",
    },
    ColorToken {
        name: "surface_alt",
        value: "#312c27",
        doc: "Alternate / nested panel surface.",
    },
    ColorToken {
        name: "surface_hover",
        value: "#3a3836",
        doc: "Hover state for surface elements.",
    },
    ColorToken {
        name: "sidebar",
        value: "#211e1b",
        doc: "Sidebar / tree column background.",
    },
    ColorToken {
        name: "input_bg",
        value: "#1c1917",
        doc: "Text-input fill (matches window bg).",
    },
    ColorToken {
        name: "image_canvas",
        value: "#141210",
        doc: "Image-canvas backdrop behind the loupe.",
    },
    // --- Text ---
    ColorToken {
        name: "text_main",
        value: "#f2efe9",
        doc: "Primary text color.",
    },
    ColorToken {
        name: "text_muted",
        value: "rgba(242, 239, 233, 0.64)",
        doc: "Secondary / metadata text color.",
    },
    // --- Borders ---
    ColorToken {
        name: "border",
        value: "#39342f",
        doc: "Default border / divider.",
    },
    ColorToken {
        name: "border_hi",
        value: "rgba(242, 239, 233, 0.32)",
        doc: "Active ticks (drag-bar center tick), grab handles. \
              Responsive-program S0a (#581). One tier up from `border` \
              to preserve contrast headroom.",
    },
    // --- Accent ---
    ColorToken {
        name: "primary",
        value: "#c4493a",
        doc: "Brand primary (selection, primary action).",
    },
    ColorToken {
        name: "primary_dim",
        value: "#422016",
        doc: "Dimmed primary (hover-of-selected, badge fill).",
    },
    // --- Semantic signals ---
    ColorToken {
        name: "warn",
        value: "#e0a93c",
        doc: "Low-confidence signals (e.g. person detection chips). \
              Tailwind amber-400. Responsive-program S0a (#581).",
    },
    // --- Overlays (rgba) ---
    // CSS literal `0.1` (not `0.10`) — prettier normalizes the longer form
    // and we want emitted files to round-trip through `prettier --check`.
    ColorToken {
        name: "bg_hover",
        value: "rgba(255, 255, 255, 0.06)",
        doc: "Hover overlay (white at 6% opacity).",
    },
    ColorToken {
        name: "bg_active",
        value: "rgba(255, 255, 255, 0.1)",
        doc: "Active / pressed overlay (white at 10% opacity).",
    },
    // --- Semantic banner tints ---
    ColorToken {
        name: "success_bg",
        value: "rgba(34, 197, 94, 0.15)",
        doc: "Success banner fill.",
    },
    ColorToken {
        name: "success_text",
        value: "#4fb37a",
        doc: "Success banner text.",
    },
    ColorToken {
        name: "error_bg",
        value: "rgba(239, 68, 68, 0.15)",
        doc: "Error banner fill.",
    },
    ColorToken {
        name: "error_text",
        value: "#f87171",
        doc: "Error banner text.",
    },
    // Lowercase hex — prettier normalizes to lowercase, and we want emitted
    // files to round-trip through `prettier --check`.
    ColorToken {
        name: "star",
        value: "#ef9f27",
        doc: "Star-rating glyph color.",
    },
];

// -------------------------------------------------------------------------
// Motion
// -------------------------------------------------------------------------

/// The light value of each colour in `COLOR_TOKENS`, for apps that follow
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

/// A motion token (duration + easing string).
///
/// Durations are integer milliseconds — Swift wraps as `Animation` with
/// `duration: Double(ms) / 1000.0`, SCSS emits `<ms>ms`, TS uses the raw
/// integer.
///
/// `ease` is a CSS easing-function string. Swift translates the
/// `cubic-bezier(...)` ones via `Animation.timingCurve(...)`; the named
/// easings (`ease-in-out`, `ease-out`, `linear`) map to
/// `Animation.easeInOut` / `easeOut` / `linear` at the call site.
pub struct MotionToken {
    pub name: &'static str,
    pub ms: u32,
    pub ease: &'static str,
    pub doc: &'static str,
}

/// Responsive-program S0a (#581). Duration + easing tokens for shell
/// transitions, sheet present/dismiss, group/tool swap, chrome hide,
/// filter fade.
pub const MOTION_TOKENS: &[MotionToken] = &[
    MotionToken {
        name: "drawer",
        ms: 240,
        ease: "cubic-bezier(0.22, 1, 0.36, 1)",
        doc: "Drawer open/close (sidebar collapse on tablet/desktop). \
              Not used on phone (tab-bar shell has no drawer).",
    },
    MotionToken {
        name: "push",
        ms: 320,
        ease: "cubic-bezier(0.32, 0.72, 0, 1)",
        doc: "Push transition (iOS-system feel).",
    },
    MotionToken {
        name: "sheet_present",
        ms: 320,
        ease: "cubic-bezier(0.32, 0.72, 0, 1)",
        doc: "Sheet present.",
    },
    MotionToken {
        name: "sheet_dismiss",
        ms: 280,
        ease: "cubic-bezier(0.32, 0.72, 0, 1)",
        doc: "Sheet dismiss.",
    },
    MotionToken {
        name: "group_swap",
        ms: 120,
        ease: "ease-in-out",
        doc: "Editor group/tool tab swap.",
    },
    MotionToken {
        name: "chrome_hide",
        ms: 180,
        ease: "ease-out",
        doc: "Loupe chrome auto-hide.",
    },
    MotionToken {
        name: "filter_fade",
        ms: 120,
        ease: "linear",
        doc: "Library filter chip change cross-fade.",
    },
];

// -------------------------------------------------------------------------
// Radii
// -------------------------------------------------------------------------

/// A corner-radius token, in pixels.
pub struct RadiusToken {
    /// snake_case key. Mapped to camelCase in Swift/TS, kebab-case in SCSS,
    /// PascalCase in WinUI XAML resource keys.
    pub name: &'static str,
    pub px: f64,
    pub doc: &'static str,
}

/// Radius scale from the unified design-system guide
/// (docs/superpowers/specs/2026-08-22-maple-ui-design-system-design.md).
/// `full` is emitted as a large fixed value (the standard CSS "pill" trick)
/// since a percentage-based radius has no single numeric equivalent that's
/// meaningful across all three platforms.
pub const RADIUS_TOKENS: &[RadiusToken] = &[
    RadiusToken {
        name: "xs",
        px: 4.0,
        doc: "Chips, keyboard-hint pills, mention pills.",
    },
    RadiusToken {
        name: "sm",
        px: 6.0,
        doc: "Icon buttons and hover targets.",
    },
    RadiusToken {
        name: "md",
        px: 8.0,
        doc: "Buttons, inputs, cards, toasts, widget containers — the workhorse default.",
    },
    RadiusToken {
        name: "lg",
        px: 12.0,
        doc: "Composer, dialogs, floating panels.",
    },
    RadiusToken {
        name: "xl",
        px: 16.0,
        doc: "Large feature cards.",
    },
    RadiusToken {
        name: "xxl",
        px: 24.0,
        doc: "Hero panels and large marketing-scale surfaces.",
    },
    RadiusToken {
        name: "full",
        px: 9999.0,
        doc: "Fully round — avatars, badges, filter chips.",
    },
];

// -------------------------------------------------------------------------
// Spacing
// -------------------------------------------------------------------------

/// A spacing-scale token, in pixels. The 4px grid from the unified guide.
pub struct SpacingToken {
    pub name: &'static str,
    pub px: u32,
    pub doc: &'static str,
}

pub const SPACING_TOKENS: &[SpacingToken] = &[
    SpacingToken {
        name: "xs",
        px: 4,
        doc: "Icon padding.",
    },
    SpacingToken {
        name: "sm",
        px: 8,
        doc: "Inline padding.",
    },
    SpacingToken {
        name: "md",
        px: 16,
        doc: "Buttons.",
    },
    SpacingToken {
        name: "lg",
        px: 24,
        doc: "Card padding.",
    },
    SpacingToken {
        name: "xl",
        px: 32,
        doc: "Section breaks.",
    },
    SpacingToken {
        name: "xxl",
        px: 48,
        doc: "Page-level spacing.",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_tokens_are_non_empty_and_unique() {
        assert!(!COLOR_TOKENS.is_empty());
        let mut names: Vec<&str> = COLOR_TOKENS.iter().map(|t| t.name).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "duplicate color-token name");
    }

    #[test]
    fn motion_tokens_are_non_empty_and_unique() {
        assert!(!MOTION_TOKENS.is_empty());
        let mut names: Vec<&str> = MOTION_TOKENS.iter().map(|t| t.name).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "duplicate motion-token name");
    }

    #[test]
    fn color_values_look_like_hex_or_rgba() {
        for tok in COLOR_TOKENS {
            let v = tok.value;
            assert!(
                v.starts_with('#') || v.starts_with("rgba("),
                "color `{}` has value `{}` — expected `#...` or `rgba(...)`",
                tok.name,
                v,
            );
        }
    }

    fn value_of(name: &str) -> &'static str {
        COLOR_TOKENS
            .iter()
            .find(|t| t.name == name)
            .map(|t| t.value)
            .unwrap_or_else(|| panic!("no colour token `{name}`"))
    }

    fn airport_ink(step: &str) -> String {
        let dark = &crate::airport_tokens::AIRPORT_THEMES[0];
        let alpha = crate::airport_tokens::AIRPORT_INK_STEPS
            .iter()
            .find(|(name, _)| *name == step)
            .map(|(_, alpha)| *alpha)
            .unwrap_or_else(|| panic!("no ink step `{step}`"));
        let channel = |i: usize| u8::from_str_radix(&dark.ink[i..i + 2], 16).unwrap_or(0);
        format!(
            "rgba({}, {}, {}, {alpha})",
            channel(1),
            channel(3),
            channel(5)
        )
    }

    #[test]
    fn colours_follow_the_airport_dark_theme() {
        let dark = &crate::airport_tokens::AIRPORT_THEMES[0];
        assert_eq!(dark.name, "dark");
        let pairs = [
            ("bg", dark.base),
            ("input_bg", dark.base),
            ("surface", dark.raised),
            ("surface_alt", dark.float),
            ("sidebar", dark.side),
            ("image_canvas", dark.photo),
            ("text_main", dark.ink),
            ("border", dark.line),
            ("primary", crate::airport_tokens::AIRPORT_MARKER),
            ("warn", dark.changed),
            ("success_text", dark.done),
        ];
        for (name, expected) in pairs {
            assert_eq!(value_of(name), expected, "{name}");
        }
        assert_eq!(value_of("text_muted"), airport_ink("ink_3"));
        assert_eq!(value_of("border_hi"), airport_ink("ink_4"));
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
        assert_eq!(light_value("image_canvas"), Some(value_of("image_canvas")));
        assert_eq!(light_value("star"), Some(value_of("star")));
    }

    #[test]
    fn known_tokens_present() {
        // Spot-check that the headline S0a additions survived the move.
        assert!(COLOR_TOKENS.iter().any(|t| t.name == "border_hi"));
        assert!(COLOR_TOKENS.iter().any(|t| t.name == "warn"));
        assert!(MOTION_TOKENS.iter().any(|t| t.name == "drawer"));
        assert!(MOTION_TOKENS.iter().any(|t| t.name == "filter_fade"));
    }

    #[test]
    fn radius_tokens_are_non_empty_and_unique() {
        assert!(!RADIUS_TOKENS.is_empty());
        let mut names: Vec<&str> = RADIUS_TOKENS.iter().map(|t| t.name).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "duplicate radius-token name");
    }

    #[test]
    fn spacing_tokens_are_non_empty_and_unique() {
        assert!(!SPACING_TOKENS.is_empty());
        let mut names: Vec<&str> = SPACING_TOKENS.iter().map(|t| t.name).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "duplicate spacing-token name");
    }

    #[test]
    fn radius_and_spacing_values_are_monotonic_by_declared_tier() {
        // xs < sm < md < lg < xl < xxl for both scales; `full` is the
        // deliberate outlier (a large fixed value standing in for a
        // percentage-based "fully round" radius — see its own doc comment).
        let tiers = ["xs", "sm", "md", "lg", "xl", "xxl"];
        let mut last = 0.0_f64;
        for name in tiers {
            let px = RADIUS_TOKENS.iter().find(|t| t.name == name).unwrap().px;
            assert!(
                px > last,
                "radius `{name}` ({px}) should exceed the previous tier"
            );
            last = px;
        }
        let full = RADIUS_TOKENS.iter().find(|t| t.name == "full").unwrap().px;
        assert!(
            full > last,
            "radius `full` should exceed every numeric tier"
        );

        let mut last = 0;
        for name in tiers {
            let px = SPACING_TOKENS.iter().find(|t| t.name == name).unwrap().px;
            assert!(
                px > last,
                "spacing `{name}` ({px}) should exceed the previous tier"
            );
            last = px;
        }
    }

    #[test]
    fn known_radius_and_spacing_values_match_the_unified_guide() {
        // Spot-check the values the unified-style-guide design spec called
        // out explicitly (docs/superpowers/specs/2026-08-22-maple-ui-design-system-design.md).
        assert_eq!(
            RADIUS_TOKENS.iter().find(|t| t.name == "md").unwrap().px,
            8.0
        );
        assert_eq!(
            RADIUS_TOKENS.iter().find(|t| t.name == "xs").unwrap().px,
            4.0
        );
        assert_eq!(
            SPACING_TOKENS.iter().find(|t| t.name == "md").unwrap().px,
            16
        );
        assert_eq!(
            SPACING_TOKENS.iter().find(|t| t.name == "xxl").unwrap().px,
            48
        );
    }
}
