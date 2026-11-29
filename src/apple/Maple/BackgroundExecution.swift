// BackgroundExecution.swift
//
// A short UIKit background assertion around work that must finish when the
// app is backgrounded.

#if os(iOS)
import UIKit

/// Minimal UIKit background-task assertion: an identifier box with an
/// idempotent `end()`. The one shared holder of `beginBackgroundTask` in the
/// app target (#2950); `AppShell`'s preview-persist-on-background uses it
/// (best-effort: its expiration handler just releases the assertion).
///
/// `@MainActor` (hence Sendable) so the `@Sendable` expiration handler and a
/// completion path can share it without capturing a mutable local.
@MainActor
final class BackgroundTaskAssertion {
    private var identifier: UIBackgroundTaskIdentifier = .invalid

    /// Acquire the assertion. False means iOS declined to grant background
    /// time at all; `AppShell.persistPreviewOnBackground` then proceeds
    /// unprotected.
    func begin(name: String, onExpiration: @escaping @MainActor @Sendable () -> Void) -> Bool {
        identifier = UIApplication.shared.beginBackgroundTask(
            withName: name,
            expirationHandler: onExpiration
        )
        return identifier != .invalid
    }

    /// Idempotent, so whichever of the completion path or the OS expiration
    /// handler fires first releases the assertion exactly once.
    func end() {
        guard identifier != .invalid else { return }
        UIApplication.shared.endBackgroundTask(identifier)
        identifier = .invalid
    }
}
#endif
