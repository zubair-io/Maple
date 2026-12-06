// DesignTokens.swift — SwiftUI bindings for the raw-core canonical UI tokens.
//
// Ticket #606: the color hex strings + motion specs live in
// `raw_core::ui_tokens` and are emitted to
// `Packages/MapleCore/Sources/MapleEditModel/Generated/UITokens.swift` by
// `tools/codegen.sh`. This file is a thin SwiftUI wrapper that preserves
// the historical `MapleTokens` API surface (so call sites don't change)
// but sources every value from `MapleUITokens` instead of duplicating
// hand-written hex literals.

import SwiftUI
import MapleEditModel

// MARK: - MapleTokens

public struct MapleTokens {
    // Surfaces (sourced from raw_core::ui_tokens::COLOR_TOKENS via UITokens.swift)
    public static let bg            = Color(tokenDark: MapleUITokens.bg, light: MapleUITokens.Light.bg)
    public static let surface       = Color(tokenDark: MapleUITokens.surface, light: MapleUITokens.Light.surface)
    public static let surfaceAlt    = Color(tokenDark: MapleUITokens.surfaceAlt, light: MapleUITokens.Light.surfaceAlt)
    public static let surfaceHover  = Color(tokenDark: MapleUITokens.surfaceHover, light: MapleUITokens.Light.surfaceHover)
    public static let sidebar       = Color(tokenDark: MapleUITokens.sidebar, light: MapleUITokens.Light.sidebar)
    public static let inputBg       = Color(tokenDark: MapleUITokens.inputBg, light: MapleUITokens.Light.inputBg)
    public static let imageCanvas   = Color(tokenDark: MapleUITokens.imageCanvas, light: MapleUITokens.Light.imageCanvas)

    // Text
    public static let textMain      = Color(tokenDark: MapleUITokens.textMain, light: MapleUITokens.Light.textMain)
    public static let textMuted     = Color(tokenDark: MapleUITokens.textMuted, light: MapleUITokens.Light.textMuted)

    // Borders
    public static let border        = Color(tokenDark: MapleUITokens.border, light: MapleUITokens.Light.border)
    /// Active ticks (drag-bar center tick), grab handles. Responsive-program
    /// S0a (#581). One tier up from `border` to preserve contrast headroom.
    public static let borderHi      = Color(tokenDark: MapleUITokens.borderHi, light: MapleUITokens.Light.borderHi)

    // Accent
    public static let primary       = Color(tokenDark: MapleUITokens.primary, light: MapleUITokens.Light.primary)
    public static let primaryDim    = Color(tokenDark: MapleUITokens.primaryDim, light: MapleUITokens.Light.primaryDim)

    /// Low-confidence signals (e.g. person detection chips). Tailwind amber-400.
    /// Responsive-program S0a (#581).
    public static let warn          = Color(tokenDark: MapleUITokens.warn, light: MapleUITokens.Light.warn)

    // Hover / active overlays (rgba)
    public static let bgHover       = Color(tokenDark: MapleUITokens.bgHover, light: MapleUITokens.Light.bgHover)
    public static let bgActive      = Color(tokenDark: MapleUITokens.bgActive, light: MapleUITokens.Light.bgActive)

    // Semantic
    //
    // `successBg` and `errorBg` deliberately are NOT sourced from
    // `MapleUITokens`. Pre-#606 the Swift side used SwiftUI's system
    // `Color.green` / `Color.red` at 15% alpha; the web side uses
    // Tailwind green-500 / red-500 at the same alpha. That platform drift
    // pre-dates #606 — closing it is a value change, and this ticket is
    // value-flow only (consolidating the value choice is a follow-up).
    // Hex colors (`successText`, `errorText`, `star`) DO match exactly
    // across platforms, so they flow through `MapleUITokens` as expected.
    public static let successBg     = Color.green.opacity(0.15)
    public static let successText   = Color(tokenDark: MapleUITokens.successText, light: MapleUITokens.Light.successText)
    public static let errorBg       = Color.red.opacity(0.15)
    public static let errorText     = Color(tokenDark: MapleUITokens.errorText, light: MapleUITokens.Light.errorText)
    public static let star          = Color(tokenDark: MapleUITokens.star, light: MapleUITokens.Light.star)

    // MARK: - Typography
    //
    // Bundled type scale per docs/design/responsive-program/s0-primitives.md
    // §3.4. Fonts registered via CTFontManagerRegisterFontsForURL in
    // MapleApp.init (today's Xcode 17 / SDK 26.4 Info.plist synthesizer does
    // not emit INFOPLIST_KEY_UIAppFonts into the built plist, so Core Text
    // is the working loader); .ttf files live in Maple/Resources/Fonts/. SF
    // Mono is system-provided on Apple (no bundle needed); web ships
    // JetBrains Mono for cross-browser consistency.
    //
    // Naming vocabulary mirrors the spec table — `sourceTitle`, `sheetTitle`,
    // `body`, `rowLabel`, `eyebrow`, `chipLabel`, `toolLabel`, `valueChip`,
    // `filename`. Avoid `.font(.system(size: …))` at call sites so the type
    // hierarchy stays in one place.
    public enum Typography {
        /// Big serif title for source / library headers (Library, Pictures, etc).
        /// Apply `.tracking(-0.5)` at call site per spec.
        public static let sourceTitle = Font.custom("Merriweather-Bold", size: 28)
        /// Sheet title — info sheet header, modal headers.
        public static let sheetTitle = Font.custom("Merriweather-Bold", size: 17)
        /// Generic body text — secondary metadata, hints, descriptive copy.
        public static let body = Font.custom("Lato-Regular", size: 13)
        /// Default row label — sidebar entries, info-row values, list items.
        public static let rowLabel = Font.custom("Lato-Regular", size: 14)
        /// Tool / pill labels in the editor row.
        public static let toolLabel = Font.custom("Lato-Regular", size: 10)
        /// Chip label — filter chips, status pills.
        public static let chipLabel = Font.custom("Lato-Bold", size: 11)
        /// Eyebrow / section header. Apply `.tracking(...)` and `.uppercased()`
        /// at the call site (already up-cased) so the SCSS / Tailwind variants
        /// stay in lockstep.
        public static let eyebrow = Font.custom("Lato-Bold", size: 10)
        /// Mono numeric chip — slider value readouts. Pair with
        /// `.monospacedDigit()` at the call site.
        public static let valueChip = Font.system(size: 11, weight: .regular, design: .monospaced)
        /// Filenames in chrome (filmstrip captions, EXIF "File name" row).
        public static let filename = Font.system(size: 12, weight: .regular, design: .monospaced)
    }

    // MARK: - Spacing
    //
    // 4-pt grid. Use the named tokens at call sites — `.padding(MapleTokens.Spacing.row)`
    // — so visual rhythm stays consistent and a future tweak lands in one place.
    public enum Spacing {
        /// Vertical padding inside one list/tree row.
        public static let rowVertical: CGFloat   = 8
        /// Horizontal padding for one list/tree row.
        public static let rowHorizontal: CGFloat = 12
        /// Indent applied per depth level in the tree sidebar.
        public static let treeIndent: CGFloat    = 16
        /// Gap between an icon and its label inside a row.
        public static let iconLabelGap: CGFloat  = 10
        /// Vertical gap between sibling sections in a panel.
        public static let sectionGap: CGFloat    = 16
        /// Horizontal padding for section content (panel inset).
        public static let panelInset: CGFloat    = 16
        /// Fixed height for every sidebar section-header bar (FOLDERS,
        /// PHOTOS LIBRARY, CONNECTIONS —
        /// #2271). Previously each header sized itself intrinsically from
        /// `.padding(.vertical, 6)` around the chevron + eyebrow-font label;
        /// that rendered consistently ONLY because every header happened to
        /// use the same icon/font/padding recipe. Promoting the height to a
        /// named token makes that consistency explicit and gives a future
        /// header (a different icon, a trailing control) one place to match
        /// rather than a value to reverse-engineer.
        ///
        /// Value: measured render of the existing recipe — an 11pt
        /// `chevron.down`/calendar glyph plus the 10pt `eyebrow` label inside
        /// 6pt top/bottom padding — is ~26-28pt tall; 30pt keeps the prior
        /// visual rhythm with a hair of breathing room rather than clipping
        /// the taller of the two glyphs.
        public static let sectionHeaderHeight: CGFloat = 30
    }

    // MARK: - Radius
    //
    // Ticket #959: ~30 call sites hardcoded `cornerRadius:` literals instead
    // of a shared token, and the value `18` was independently redefined in
    // two places (`BottomSheet.swift`, `AppShellIPhoneDrawerGeometry.swift`).
    // Sourced from `raw_core::ui_tokens::RADIUS_TOKENS` via
    // `MapleUITokens`, same as every other category on this page.
    public enum Radius {
        public static let xs: CGFloat  = MapleUITokens.radiusXs
        public static let sm: CGFloat  = MapleUITokens.radiusSm
        public static let md: CGFloat  = MapleUITokens.radiusMd
        public static let lg: CGFloat  = MapleUITokens.radiusLg
        public static let xl: CGFloat  = MapleUITokens.radiusXl
        public static let xxl: CGFloat = MapleUITokens.radiusXxl
        public static let full: CGFloat = MapleUITokens.radiusFull
    }

    // MARK: - Motion
    //
    // Responsive-program S0a (#581). Duration + easing tokens for shell
    // transitions, sheet present/dismiss, group/tool swap, chrome hide,
    // filter fade. Ticket #606: durations + easing strings now come from
    // `MapleUITokens.Motion` (generated from raw_core::ui_tokens).
    // SwiftUI translation lives here — `cubic-bezier(...)` strings map to
    // `Animation.timingCurve(...)`, named CSS easings to the matching
    // `Animation.easeInOut` / `easeOut` / `linear` constructors.
    public enum Motion {
        /// Drawer open/close (240ms, ease-default). Sidebar collapse on
        /// tablet/desktop; not used on phone (tab-bar shell has no drawer).
        public static let drawer = Animation.timingCurve(
            0.22, 1, 0.36, 1,
            duration: MapleUITokens.Motion.drawer.seconds
        )
        /// Push transition (320ms, iOS system / .snappy).
        public static let push = Animation.snappy(duration: MapleUITokens.Motion.push.seconds)
        /// Sheet present (320ms).
        public static let sheetPresent = Animation.snappy(duration: MapleUITokens.Motion.sheetPresent.seconds)
        /// Sheet dismiss (280ms).
        public static let sheetDismiss = Animation.snappy(duration: MapleUITokens.Motion.sheetDismiss.seconds)
        /// Editor group/tool tab swap (120ms ease-in-out).
        public static let groupSwap = Animation.easeInOut(duration: MapleUITokens.Motion.groupSwap.seconds)
        /// Editor chrome auto-hide (180ms ease-out).
        public static let chromeHide = Animation.easeOut(duration: MapleUITokens.Motion.chromeHide.seconds)
        /// Library filter chip change cross-fade (120ms linear).
        public static let filterFade = Animation.linear(duration: MapleUITokens.Motion.filterFade.seconds)
    }
}

// MARK: - Color from token string
//
// `MapleUITokens` exposes raw CSS-style strings — either `#rrggbb` (or
// `#RRGGBB`) hex literals, or `rgba(r, g, b, a)` with integer 0-255
// components and a 0-1 alpha. This initializer handles both forms so
// generated tokens flow straight in.

extension Color {
    /// Build a SwiftUI `Color` from a `MapleUITokens` string. Accepts either
    /// `#rrggbb` hex or `rgba(R, G, B, A)`. Falls back to opaque magenta on
    /// a parse failure so the bug is loud, not silent.
    public init(token: String) {
        if token.hasPrefix("#") {
            self = Color(hex: token)
        } else if let rgba = Color.parseRgba(token) {
            self.init(red: rgba.r, green: rgba.g, blue: rgba.b, opacity: rgba.a)
        } else {
            self = Color(red: 1, green: 0, blue: 1) // magenta on parse failure
        }
    }

    /// A colour that resolves to `dark` in a dark appearance and `light`
    /// otherwise. A token with the same value in both stays a plain colour.
    public init(tokenDark dark: String, light: String) {
        guard dark != light else {
            self.init(token: dark)
            return
        }
        #if canImport(UIKit)
        let darkColor = UIColor(Color(token: dark))
        let lightColor = UIColor(Color(token: light))
        self.init(uiColor: UIColor { traits in
            traits.userInterfaceStyle == .dark ? darkColor : lightColor
        })
        #elseif canImport(AppKit)
        let darkColor = NSColor(Color(token: dark))
        let lightColor = NSColor(Color(token: light))
        self.init(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? darkColor : lightColor
        })
        #else
        self.init(token: dark)
        #endif
    }

    public init(hex: String) {
        let hex = hex.trimmingCharacters(in: CharacterSet(charactersIn: "#"))
        let scanner = Scanner(string: hex)
        var int: UInt64 = 0
        scanner.scanHexInt64(&int)
        let r = Double((int >> 16) & 0xFF) / 255.0
        let g = Double((int >> 8)  & 0xFF) / 255.0
        let b = Double(int         & 0xFF) / 255.0
        self.init(red: r, green: g, blue: b)
    }

    /// Parse `rgba(R, G, B, A)` where R/G/B are 0-255 integers and A is a
    /// 0-1 decimal. Whitespace flexibility matches CSS.
    fileprivate static func parseRgba(_ s: String) -> (r: Double, g: Double, b: Double, a: Double)? {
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

// MARK: - Maple Settings form styling

extension View {
    /// Replaces a `Form`/`List`'s default system grouped background with
    /// `MapleTokens.bg` so pushed iPhone Settings sub-screens
    /// (`GeneralSettingsTab`, `PanoSettingsView`, …)
    /// match `PhoneSettingsView`'s root list instead of the OS's cooler
    /// gray. Responsive-program S8 follow-up (#1903). No-op on macOS —
    /// the Mac `SettingsView` modal keeps its native system appearance
    /// per docs/design/responsive-program/s8-settings.md §2 ("Tablet /
    /// Desktop unchanged").
    public func mapleSettingsBackground() -> some View {
        #if os(iOS)
        self
            .scrollContentBackground(.hidden)
            .background(MapleTokens.bg)
        #else
        self
        #endif
    }
}

// StarView / FlagBadge were deleted in the Maple UI adoption epic (#3019,
// wave MA4) — their one call site (PhotoThumbnailCell's desktop badge row)
// now delegates to MapleUI's `MuiRatingFlags(readonly:)`. See
// PhotoThumbnailCell.swift.
