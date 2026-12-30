// MapleCore — Swift side of the photo pipeline.
//
// Slice 10c responsibilities (per docs/spec/12-maple-apps-spec.md § 09 +
// docs/spec/00-overview.md "Apple (Swift)"):
//   - Wrap RawPipeline.xcframework (built from src/raw-pipeline/raw-ffi)
//   - EditSession (per-image transient state)
//   - ImageEditPipeline (CIFilter chain + custom Metal kernels)
//   - XMPSidecarStore (actor, reads/writes XMP sidecars)
//   - RenderedPreviewCache (disk-backed JPEG cache)
//   - Source adapters: FilesystemSource, PhotoKitSource, SMBSource

import Foundation

public enum MapleCore {
    /// The running app's marketing version, e.g. "0.1.6".
    ///
    /// Read from the generated Info.plist (`CFBundleShortVersionString`),
    /// which Xcode fills from the `MARKETING_VERSION` build setting.
    /// `MARKETING_VERSION` is stamped from the canonical version in
    /// `src/maple/package.json` by `tools/sync-release-version.sh`, so
    /// there is no version constant to keep in sync here. Falls back to
    /// "unknown" when the plist key is absent (e.g. `swift test`, where
    /// `Bundle.main` is the test runner, not the app) rather than
    /// reporting a hardcoded number that could drift from a release.
    public static var shortVersion: String {
        stamped(key: "CFBundleShortVersionString")
    }

    /// The running app's build number (`CFBundleVersion`, from
    /// `CURRENT_PROJECT_VERSION`), or "unknown" if unstamped.
    public static var buildNumber: String {
        stamped(key: "CFBundleVersion")
    }

    /// "MapleCore <shortVersion>" — the form Settings > About displays.
    public static func version() -> String {
        "MapleCore \(shortVersion)"
    }

    private static func stamped(key: String) -> String {
        guard let value = Bundle.main.infoDictionary?[key] as? String, !value.isEmpty else {
            return "unknown"
        }
        return value
    }
}
