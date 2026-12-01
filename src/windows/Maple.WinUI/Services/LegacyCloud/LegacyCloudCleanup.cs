// Removes what the retired Maple server client (#6319) left on a machine
// that ran an earlier build: the Explorer sync root, the server caches, the
// saved server address and refresh token, and the maple-app:// handler.
// Every step is a no-op once its leftover is gone, so it runs on each
// launch without a marker. The platform calls are injected so the order and
// the keep-what-isn't-Maple's rules are tested off Windows.

using System;
using System.IO;
using System.Text.Json;

namespace Maple.WinUI.Services.LegacyCloud
{
    internal sealed record LegacyCloudPaths(
        string SyncRoot, string ServerCache, string ServerTransfers, string SettingsFile)
    {
        internal static LegacyCloudPaths ForCurrentUser()
        {
            var appData = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Maple");
            return new(
                Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Maple Cloud"),
                Path.Combine(appData, "cloud"),
                Path.Combine(appData, "AdjustmentTransfers", "cloud"),
                Path.Combine(appData, "settings.json"));
        }
    }

    internal sealed record LegacyCloudPlatform(
        Func<string, bool> IsMapleSyncRoot,
        CleanupProbes Probes,
        Func<string, int> UnregisterSyncRoot,
        Action RemoveProtocolHandler);

    internal readonly record struct LegacyCloudReport(
        CleanupResult? SyncRoot, bool RemovedServerCache, bool RemovedServerTransfers);

    internal static class LegacyCloudCleanup
    {
        private static readonly string[] LegacySettingsFields = { "CloudServerUrl", "CloudRefreshTokenProtected" };

        internal static LegacyCloudReport Run(LegacyCloudPaths paths, LegacyCloudPlatform platform)
        {
            var syncRoot = Step("sync root", () => RetireSyncRoot(paths.SyncRoot, platform));
            var cache = Step("server cache", () => DeleteTree(paths.ServerCache));
            var transfers = Step("server transfers", () => DeleteTree(paths.ServerTransfers));
            Step("protocol handler", () => { platform.RemoveProtocolHandler(); return true; });
            return new LegacyCloudReport(syncRoot, cache, transfers);
        }

        /// <summary>Drops the saved server address and refresh token. Runs on
        /// the launch thread, before anything else writes settings, because a
        /// rewrite racing another settings write could lose that write.</summary>
        internal static bool RetireSettings(string settingsFile, Action rewriteSettings) =>
            Step("settings", () =>
            {
                if (!HasLegacySettingsFields(settingsFile))
                    return false;
                rewriteSettings();
                return true;
            });

        /// <summary>The sweep runs before unregistering: once the root is
        /// unregistered, the placeholder state the probes read is gone and
        /// every item would look like a plain file to keep. Unregistering
        /// runs whatever the sweep did, so no root stays registered to a
        /// provider that no longer exists.</summary>
        private static CleanupResult? RetireSyncRoot(string root, LegacyCloudPlatform platform)
        {
            if (!platform.IsMapleSyncRoot(root))
                return null;
            var swept = SyncRootSweep.Sweep(root, platform.Probes);
            var hr = platform.UnregisterSyncRoot(root);
            DiagLog.Write(
                $"[legacy-cloud] sync root: removed {swept.Removed} placeholders, kept {swept.Preserved} local items, unregistered (0x{hr:X8})");
            return swept;
        }

        private static bool DeleteTree(string directory)
        {
            if (!Directory.Exists(directory))
                return false;
            Directory.Delete(directory, recursive: true);
            return true;
        }

        internal static bool HasLegacySettingsFields(string settingsFile)
        {
            if (!File.Exists(settingsFile))
                return false;
            try
            {
                using var document = JsonDocument.Parse(File.ReadAllText(settingsFile));
                return document.RootElement.ValueKind == JsonValueKind.Object
                    && Array.Exists(LegacySettingsFields, field => document.RootElement.TryGetProperty(field, out _));
            }
            catch (JsonException)
            {
                return false;
            }
        }

        private static T? Step<T>(string name, Func<T> step)
        {
            try { return step(); }
            catch (Exception ex)
            {
                DiagLog.Write($"[legacy-cloud] {name} cleanup failed: {ex.Message}");
                return default;
            }
        }
    }
}
