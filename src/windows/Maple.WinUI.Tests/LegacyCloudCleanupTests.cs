using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using Maple.WinUI.Services.LegacyCloud;
using Xunit;

namespace Maple.WinUI.Tests;

public sealed class LegacyCloudCleanupTests : IDisposable
{
    private readonly string _home = Path.Combine(Path.GetTempPath(), "maple-legacy-cloud-" + Guid.NewGuid().ToString("N"));
    private readonly List<string> _calls = new();
    private readonly HashSet<string> _placeholders = new(StringComparer.Ordinal);
    private int _unregisterResult;

    private sealed class Disconnect(Action onDispose) : IDisposable
    {
        public void Dispose() => onDispose();
    }

    private LegacyCloudPaths Paths => new(
        Path.Combine(_home, "Maple Cloud"),
        Path.Combine(_home, "Maple", "cloud"),
        Path.Combine(_home, "Maple", "AdjustmentTransfers", "cloud"),
        Path.Combine(_home, "Maple", "settings.json"));

    public void Dispose()
    {
        if (Directory.Exists(_home))
            Directory.Delete(_home, recursive: true);
    }

    private LegacyCloudPlatform Platform(bool mapleSyncRoot) => new(
        path =>
        {
            _calls.Add("probe-root");
            return mapleSyncRoot && Directory.Exists(path);
        },
        _ =>
        {
            _calls.Add("connect");
            return new Disconnect(() => _calls.Add("disconnect"));
        },
        new CleanupProbes(RemoveIfPlaceholder, _ => RemovalOutcome.NotEligible),
        path =>
        {
            _calls.Add(Directory.Exists(path) ? "unregister-with-folder" : "unregister");
            return _unregisterResult;
        },
        () => _calls.Add("protocol"));

    private RemovalOutcome RemoveIfPlaceholder(string path)
    {
        if (!_placeholders.Contains(Path.GetFullPath(path)))
            return RemovalOutcome.NotEligible;
        if (Directory.Exists(path))
            Directory.Delete(path);
        else
            File.Delete(path);
        _calls.Add("swept");
        return RemovalOutcome.Removed;
    }

    private string Write(string path, string text = "x")
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, text);
        return path;
    }

    [Fact]
    public void MaplesSyncRoot_IsSweptBeforeItIsUnregistered()
    {
        var placeholder = Write(Path.Combine(Paths.SyncRoot, "Library", "a.dng"));
        _placeholders.Add(Path.GetFullPath(placeholder));
        _placeholders.Add(Path.GetFullPath(Path.Combine(Paths.SyncRoot, "Library")));

        var report = LegacyCloudCleanup.Run(Paths, Platform(mapleSyncRoot: true));

        Assert.Equal(
            new[] { "probe-root", "connect", "swept", "swept", "disconnect", "unregister-with-folder", "protocol" },
            _calls);
        Assert.Equal(new CleanupResult(1, 0), report.SyncRoot);
        Assert.False(Directory.Exists(Paths.SyncRoot));
    }

    [Fact]
    public void AFailedUnregister_KeepsTheFolderSoTheNextLaunchRetries()
    {
        var placeholder = Write(Path.Combine(Paths.SyncRoot, "a.dng"));
        _placeholders.Add(Path.GetFullPath(placeholder));
        _unregisterResult = unchecked((int)0x80070005);

        LegacyCloudCleanup.Run(Paths, Platform(mapleSyncRoot: true));

        Assert.False(File.Exists(placeholder));
        Assert.True(Directory.Exists(Paths.SyncRoot));
    }

    [Fact]
    public void LocalFilesInMaplesSyncRoot_AreKeptAndTheRootIsStillUnregistered()
    {
        var edited = Write(Path.Combine(Paths.SyncRoot, "edited.dng"));

        var report = LegacyCloudCleanup.Run(Paths, Platform(mapleSyncRoot: true));

        Assert.True(File.Exists(edited));
        Assert.Contains("unregister-with-folder", _calls);
        Assert.Equal(new CleanupResult(0, 1), report.SyncRoot);
    }

    [Fact]
    public void AFolderThatIsNotMaplesSyncRoot_IsLeftAlone()
    {
        var theirs = Write(Path.Combine(Paths.SyncRoot, "theirs.jpg"));
        _placeholders.Add(Path.GetFullPath(theirs));

        var report = LegacyCloudCleanup.Run(Paths, Platform(mapleSyncRoot: false));

        Assert.True(File.Exists(theirs));
        Assert.Null(report.SyncRoot);
        Assert.DoesNotContain(_calls, call => call.StartsWith("unregister", StringComparison.Ordinal));
    }

    [Fact]
    public void ServerCachesAreDeleted_AndTheRestOfMaplesDataIsNot()
    {
        Write(Path.Combine(Paths.ServerCache, "changes", "cursor.json"));
        Write(Path.Combine(Paths.ServerTransfers, "snapshot.json"));
        var localTransfer = Write(Path.Combine(_home, "Maple", "AdjustmentTransfers", "local", "snapshot.json"));
        var thumbs = Write(Path.Combine(_home, "Maple", "thumbs", "a.avif"));

        var report = LegacyCloudCleanup.Run(Paths, Platform(mapleSyncRoot: false));

        Assert.True(report.RemovedServerCache);
        Assert.True(report.RemovedServerTransfers);
        Assert.False(Directory.Exists(Paths.ServerCache));
        Assert.False(Directory.Exists(Paths.ServerTransfers));
        Assert.True(File.Exists(localTransfer));
        Assert.True(File.Exists(thumbs));
    }

    [Fact]
    public void ACleanMachine_IsANoOp()
    {
        var report = LegacyCloudCleanup.Run(Paths, Platform(mapleSyncRoot: true));

        Assert.Equal(new LegacyCloudReport(null, false, false), report);
        Assert.Equal(new[] { "probe-root", "protocol" }, _calls);
    }

    [Fact]
    public void AFailingStep_DoesNotStopTheOthers()
    {
        Write(Path.Combine(Paths.ServerCache, "a.avif"));
        var platform = Platform(mapleSyncRoot: true) with
        {
            IsMapleSyncRoot = _ => throw new DllNotFoundException("cldapi.dll"),
        };

        var report = LegacyCloudCleanup.Run(Paths, platform);

        Assert.Null(report.SyncRoot);
        Assert.True(report.RemovedServerCache);
        Assert.Contains("protocol", _calls);
    }

    [Fact]
    public void ServerAddressAndToken_AreDroppedFromSettings_AndEveryOtherFieldIsKept()
    {
        Write(Paths.SettingsFile, """{ "LibraryFolders": ["C:\\Photos"], "CloudServerUrl": "https://example.test", "BrowseSort": "Rating", "CloudRefreshTokenProtected": "AQAA", "FutureField": { "a": 1 } }""");

        Assert.True(LegacyCloudCleanup.RetireSettings(Paths.SettingsFile));

        using var settings = JsonDocument.Parse(File.ReadAllText(Paths.SettingsFile));
        var root = settings.RootElement;
        Assert.False(root.TryGetProperty("CloudServerUrl", out _));
        Assert.False(root.TryGetProperty("CloudRefreshTokenProtected", out _));
        Assert.Equal(@"C:\Photos", root.GetProperty("LibraryFolders")[0].GetString());
        Assert.Equal("Rating", root.GetProperty("BrowseSort").GetString());
        Assert.Equal(1, root.GetProperty("FutureField").GetProperty("a").GetInt32());
        Assert.Empty(Directory.GetFiles(Path.GetDirectoryName(Paths.SettingsFile)!, "*.tmp"));
    }

    [Theory]
    [InlineData("""{ "LibraryFolders": [], "BrowseSort": "Name" }""")]
    [InlineData("not json")]
    [InlineData("[]")]
    public void SettingsWithoutServerFields_AreNotTouched(string json)
    {
        Write(Paths.SettingsFile, json);

        Assert.False(LegacyCloudCleanup.RetireSettings(Paths.SettingsFile));
        Assert.Equal(json, File.ReadAllText(Paths.SettingsFile));
    }

    [Fact]
    public void MissingSettings_AreNotCreated()
    {
        Assert.False(LegacyCloudCleanup.RetireSettings(Paths.SettingsFile));
        Assert.False(File.Exists(Paths.SettingsFile));
    }
}
