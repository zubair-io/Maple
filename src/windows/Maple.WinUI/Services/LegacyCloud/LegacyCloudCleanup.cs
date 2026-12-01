// Removes what the retired Maple server client (#6319) left on a machine
// that ran an earlier build: the Explorer sync root, the server caches, the
// saved server address and refresh token, and the maple-app:// handler.
// Every step is a no-op once its leftover is gone, so it runs on each
// launch without a marker. The platform calls are injected so the order and
// the keep-what-isn't-Maple's rules are tested off Windows.

using System;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;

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
        Func<string, IDisposable> ConnectForSweep,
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

        /// <summary>Drops the saved server address and refresh token from
        /// the settings file and keeps every other field as written. Runs on
        /// the launch thread, before anything else writes settings, because a
        /// rewrite racing another settings write could lose that write.</summary>
        internal static bool RetireSettings(string settingsFile) =>
            Step("settings", () =>
            {
                if (!File.Exists(settingsFile))
                    return false;
                if (JsonNode.Parse(File.ReadAllText(settingsFile)) is not JsonObject settings)
                    return false;
                var removed = LegacySettingsFields.Count(settings.Remove);
                if (removed == 0)
                    return false;
                var staged = settingsFile + ".legacy-cloud.tmp";
                File.WriteAllText(staged, settings.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
                File.Move(staged, settingsFile, overwrite: true);
                return true;
            });

        /// <summary>The sweep runs before unregistering, while a stand-in
        /// provider answers folder listings: once the root is unregistered,
        /// the placeholder state the probes read is gone, and without a
        /// provider a folder Explorer never listed cannot be entered.
        /// Unregistering runs whatever the sweep did, and the root folder goes
        /// last, only when it is empty, so a failed unregister leaves the
        /// folder for the next launch to find and retry.</summary>
        private static CleanupResult? RetireSyncRoot(string root, LegacyCloudPlatform platform)
        {
            if (!platform.IsMapleSyncRoot(root))
                return null;
            var swept = SweepConnected(root, platform);
            var hr = platform.UnregisterSyncRoot(root);
            var removedRoot = hr == 0 && swept.Preserved == 0 && TryDeleteEmptyDirectory(root);
            DiagLog.Write(
                $"[legacy-cloud] sync root: removed {swept.Removed} placeholders, kept {swept.Preserved} local items, unregistered (0x{hr:X8}), folder removed: {removedRoot}");
            return swept;
        }

        private static CleanupResult SweepConnected(string root, LegacyCloudPlatform platform)
        {
            using var connection = platform.ConnectForSweep(root);
            return SyncRootSweep.Sweep(root, platform.Probes);
        }

        private static bool TryDeleteEmptyDirectory(string directory)
        {
            try
            {
                Directory.Delete(directory);
                return true;
            }
            catch (IOException) { return false; }
            catch (UnauthorizedAccessException) { return false; }
        }

        private static bool DeleteTree(string directory)
        {
            if (!Directory.Exists(directory))
                return false;
            Directory.Delete(directory, recursive: true);
            return true;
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
