// DesignTokens.swift — SwiftUI bindings for the raw-core canonical UI tokens,
// MapleUI's own self-contained copy.
//
// MapleUI is a dependency-free local SPM package (Maple UI design system,
// Apple phase — see docs/superpowers/specs/2026-08-22-maple-ui-design-system-design.md
// §3) and cannot import MapleCore, so it cannot reuse MapleCore's
// `DesignTokens.swift` / `MapleTokens` wrapper. This file mirrors that
// wrapper's idiom (`Color(hex:)` / `Color(token:)` + a `MuiTokens` enum)
// against MapleUI's own generated `Generated/UITokens.swift` — the same
// values, emitted a second time by `tools/codegen.sh`, so the two copies
// can't drift.

import SwiftUI

// MARK: - Color from token string

extension Color {
    /// Build a SwiftUI `Color` from a `MapleUITokens` string. Accepts either
    /// `#rrggbb` hex or `rgba(R, G, B, A)`. Falls back to opaque magenta on
    /// a parse failure so the bug is loud, not silent.
    init(muiToken token: String) {
        if token.hasPrefix("#") {
            let c = Self.parseMuiHex(token)
            self.init(red: c.r, green: c.g, blue: c.b)
        } else if let rgba = Self.parseMuiRgba(token) {
            self.init(red: rgba.r, green: rgba.g, blue: rgba.b, opacity: rgba.a)
        } else {
            self = Color(red: 1, green: 0, blue: 1) // magenta on parse failure
        }
    }

    /// A colour that resolves to `dark` in a dark appearance and `light`
    /// otherwise. A token with the same value in both stays a plain colour.
    init(muiDark dark: String, light: String) {
        guard dark != light else {
            self.init(muiToken: dark)
            return
        }
        #if canImport(UIKit)
        let darkColor = UIColor(Color(muiToken: dark))
        let lightColor = UIColor(Color(muiToken: light))
        self.init(uiColor: UIColor { traits in
            traits.userInterfaceStyle == .dark ? darkColor : lightColor
        })
        #elseif canImport(AppKit)
        let darkColor = NSColor(Color(muiToken: dark))
        let lightColor = NSColor(Color(muiToken: light))
        self.init(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? darkColor : lightColor
        })
        #else
        self.init(muiToken: dark)
        #endif
    }

    init(muiHex hex: String) {
        let c = Self.parseMuiHex(hex)
        self.init(red: c.r, green: c.g, blue: c.b)
    }

    /// Parse `#rrggbb` (or `#RRGGBB`) into 0-1 RGB components. Exposed
    /// (not `fileprivate`) so `MuiTokensTests` can assert on the parsed
    /// values directly, without resolving a rendered `Color` against an
    /// environment.
    static func parseMuiHex(_ hex: String) -> (r: Double, g: Double, b: Double) {
        let hex = hex.trimmingCharacters(in: CharacterSet(charactersIn: "#"))
        let scanner = Scanner(string: hex)
        var int: UInt64 = 0
        scanner.scanHexInt64(&int)
        let r = Double((int >> 16) & 0xFF) / 255.0
        let g = Double((int >> 8) & 0xFF) / 255.0
        let b = Double(int & 0xFF) / 255.0
        return (r, g, b)
    }

    /// Parse `rgba(R, G, B, A)` where R/G/B are 0-255 integers and A is a
    /// 0-1 decimal. Whitespace flexibility matches CSS.
    static func parseMuiRgba(_ s: String) -> (r: Double, g: Double, b: Double, a: Double)? {
        let trimmed = s.trimmingCharacters(in: .whitespaces)
        guard trimmed.hasPrefix("rgba(") && trimmed.hasSuffix(")") else { return nil }
        let inside = trimmed.dropFirst("rgba(".count).dropLast()
        let parts = inside.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }
        guard parts.count == 4,
              let ri = Int(parts[0]),
              let gi = Int(parts[1]),
              let bi = Int(parts[2]),
              let a = Double(parts[3])
        else { return nil }
        return (Double(ri) / 255.0, Double(gi) / 255.0, Double(bi) / 255.0, a)
    }
}

// MARK: - MuiTokens

/// Stable SwiftUI-facing API surface for Maple UI's design tokens. Every
/// value is sourced from `MapleUITokens` (generated from
/// `raw_core::ui_tokens`) — never a hand-picked hex literal or magic number.
public enum MuiTokens {
    // MARK: Colors

    public static let bg = Color(muiDark: MapleUITokens.bg, light: MapleUITokens.Light.bg)
    public static let surface = Color(muiDark: MapleUITokens.surface, light: MapleUITokens.Light.surface)
    public static let surfaceAlt = Color(muiDark: MapleUITokens.surfaceAlt, light: MapleUITokens.Light.surfaceAlt)
    public static let surfaceHover = Color(muiDark: MapleUITokens.surfaceHover, light: MapleUITokens.Light.surfaceHover)
    public static let sidebar = Color(muiDark: MapleUITokens.sidebar, light: MapleUITokens.Light.sidebar)
    public static let inputBg = Color(muiDark: MapleUITokens.inputBg, light: MapleUITokens.Light.inputBg)
    public static let imageCanvas = Color(muiDark: MapleUITokens.imageCanvas, light: MapleUITokens.Light.imageCanvas)

    public static let textMain = Color(muiDark: MapleUITokens.textMain, light: MapleUITokens.Light.textMain)
    public static let textMuted = Color(muiDark: MapleUITokens.textMuted, light: MapleUITokens.Light.textMuted)

    public static let border = Color(muiDark: MapleUITokens.border, light: MapleUITokens.Light.border)
    public static let borderHi = Color(muiDark: MapleUITokens.borderHi, light: MapleUITokens.Light.borderHi)

    public static let primary = Color(muiDark: MapleUITokens.primary, light: MapleUITokens.Light.primary)
    public static let primaryDim = Color(muiDark: MapleUITokens.primaryDim, light: MapleUITokens.Light.primaryDim)
    /// Transit's selection ring, focus ring and current filmstrip frame.
    public static let marker = Color(muiHex: TransitTokens.marker)
    /// Transit's ink for marks drawn straight on a photo.
    public static let overPhotoInk = Color(muiHex: TransitTokens.overPhotoInk)
    /// The plate behind marks drawn on a photo, also their drop shadow.
    public static let overPhotoPlate = Color(muiToken: TransitTokens.overPhotoPlate)

    /// Transit's mark for the open tool, and for a value that was changed.
    public static let active = Color(muiDark: TransitTokens.dark.active, light: TransitTokens.light.active)
    public static let changed = Color(muiDark: TransitTokens.dark.changed, light: TransitTokens.light.changed)

    public static let warn = Color(muiDark: MapleUITokens.warn, light: MapleUITokens.Light.warn)

    public static let bgHover = Color(muiDark: MapleUITokens.bgHover, light: MapleUITokens.Light.bgHover)
    public static let bgActive = Color(muiDark: MapleUITokens.bgActive, light: MapleUITokens.Light.bgActive)

    // `successBg`/`errorBg` match MapleCore's own DesignTokens.swift: no
    // dedicated fill token exists yet in `ui_tokens.rs` (flagged in
    // button.md's Variants section), so these stay system-color-derived
    // rather than each atom guessing an alpha independently.
    public static let successBg = Color.green.opacity(0.15)
    public static let successText = Color(muiDark: MapleUITokens.successText, light: MapleUITokens.Light.successText)
    public static let errorBg = Color.red.opacity(0.15)
    public static let errorText = Color(muiDark: MapleUITokens.errorText, light: MapleUITokens.Light.errorText)
    public static let star = Color(muiDark: MapleUITokens.star, light: MapleUITokens.Light.star)

    // MARK: Radius

    public static let radiusXs = MapleUITokens.radiusXs
    public static let radiusSm = MapleUITokens.radiusSm
    public static let radiusMd = MapleUITokens.radiusMd
    public static let radiusLg = MapleUITokens.radiusLg
    public static let radiusXl = MapleUITokens.radiusXl
    public static let radiusXxl = MapleUITokens.radiusXxl
    public static let radiusFull = MapleUITokens.radiusFull

    // MARK: Spacing

    public static let spacingXs = MapleUITokens.spacingXs
    public static let spacingSm = MapleUITokens.spacingSm
    public static let spacingMd = MapleUITokens.spacingMd
    public static let spacingLg = MapleUITokens.spacingLg
    public static let spacingXl = MapleUITokens.spacingXl
    public static let spacingXxl = MapleUITokens.spacingXxl

    // MARK: Motion

    /// 200ms hover/press interaction pair — not yet tokenized in
    /// `MOTION_TOKENS` (its entries are macro transitions like
    /// `drawer`/`push`/`sheet_*`, not a generic hover/press pair). Per
    /// button.md's States section: hardcode 200ms consistently across all
    /// three platforms until a follow-up foundation task tokenizes it,
    /// rather than each atom guessing its own number.
    public static let hoverPressSeconds: Double = 0.2

    public enum Motion {
        public static let groupSwap = Animation.easeInOut(duration: MapleUITokens.Motion.groupSwap.seconds)
        public static let chromeHide = Animation.easeOut(duration: MapleUITokens.Motion.chromeHide.seconds)
        public static let filterFade = Animation.linear(duration: MapleUITokens.Motion.filterFade.seconds)
        // Added for wave 2 (toast.md §States: enter uses sheet-present,
        // exit uses sheet-dismiss). Both source pairs carry a cubic-bezier
        // ease string in `MOTION_TOKENS`, unlike groupSwap/chromeHide/
        // filterFade's plain named eases above — `.timingCurve` is
        // SwiftUI's equivalent of a CSS cubic-bezier easing function.
        public static let sheetPresent = Animation.timingCurve(0.32, 0.72, 0, 1, duration: MapleUITokens.Motion.sheetPresent.seconds)
        public static let sheetDismiss = Animation.timingCurve(0.32, 0.72, 0, 1, duration: MapleUITokens.Motion.sheetDismiss.seconds)
        // Added for wave A5 (Templates §5: Drawer Shell's open/close
        // slide) — `MOTION_TOKENS.drawer` already existed in the generated
        // file for wave 1 but had no Swift binding yet, same situation
        // sheetPresent/sheetDismiss were in before wave 2.
        public static let drawer = Animation.timingCurve(0.22, 1, 0.36, 1, duration: MapleUITokens.Motion.drawer.seconds)
    }

    // MARK: Type scale
    //
    // Text atom contract (docs/design/maple-ui/components/text.md): nine
    // named scale steps. MapleUI ships without bundled font files (that's
    // an app-level Resources concern per MapleCore's own DesignTokens.swift
    // comment about CTFontManagerRegisterFontsForURL), so these fall back to
    // system fonts at the spec'd size/weight — call sites in an app that
    // already registers Lato/Merriweather get those faces automatically
    // since `Font.custom` resolution happens by family name at draw time,
    // but MapleUI itself only guarantees size/weight/design via the system
    // face until a consuming app registers the named fonts.
    public enum TypeScale {
        public static func font(_ variant: MuiTextVariant) -> Font {
            switch variant {
            case .sourceTitle: return .custom("Merriweather-Bold", size: 28)
            case .sheetTitle: return .custom("Merriweather-Bold", size: 17)
            case .rowLabel: return .custom("Lato-Regular", size: 14)
            case .body: return .custom("Lato-Regular", size: 13)
            case .toolLabel: return .custom("Lato-Regular", size: 10)
            case .chipLabel: return .custom("Lato-Bold", size: 11)
            case .eyebrow: return .custom("Lato-Bold", size: 10)
            case .valueChip: return .system(size: 11, weight: .regular, design: .monospaced)
            case .filename: return .system(size: 12, weight: .regular, design: .monospaced)
            }
        }
    }

    /// A Transit type role in the app's bundled Lato faces. JetBrains Mono
    /// is not bundled, so `value` uses the system monospaced face. It grows
    /// with Dynamic Type as `textStyle` does.
    public static func transitFont(
        _ role: TransitTokens.TypeRole, relativeTo textStyle: Font.TextStyle = .body
    ) -> Font {
        guard role.family == "Lato" else {
            return .system(size: role.size, weight: .medium, design: .monospaced)
        }
        let face: String = switch role.weight {
        case ..<350: "Lato-Light"
        case ..<600: "Lato-Regular"
        case ..<800: "Lato-Bold"
        default: "Lato-Black"
        }
        return .custom(face, size: role.size, relativeTo: textStyle)
    }
}
