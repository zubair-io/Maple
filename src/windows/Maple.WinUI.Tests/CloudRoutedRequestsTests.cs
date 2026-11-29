using System.Net;
using Maple.WinUI.Services.Cloud;
using Xunit;

namespace Maple.WinUI.Tests;

/// <summary>Data requests take the LAN route; sign-in and token refresh stay on the registered server.</summary>
public sealed class CloudRoutedRequestsTests : IDisposable
{
    private const string TransferId = "0123456789abcdef01234567";
    private static readonly CloudRouteTiming Patient = new(
        Wait: TimeSpan.FromSeconds(10),
        Debounce: TimeSpan.FromMinutes(1),
        ReportTimeout: TimeSpan.FromSeconds(10),
        ProbeTimeout: TimeSpan.FromSeconds(10));

    private readonly RouteNode _identity = new();
    private readonly RouteNode _local = new();
    private readonly CloudRoutes _routes;
    private readonly string _cache = Path.Combine(
        Path.GetTempPath(), "maple-routed-" + Guid.NewGuid().ToString("N"));

    public CloudRoutedRequestsTests()
    {
        _identity.Report = RouteNode.Advertise(_local);
        _local.Report = RouteNode.Advertise(_local);
        _routes = new CloudRoutes(Patient, _ => true);
    }

    public void Dispose()
    {
        _routes.Dispose();
        _identity.Dispose();
        _local.Dispose();
        try { Directory.Delete(_cache, recursive: true); } catch { }
    }

    private async Task<CloudClient> SignedInAsync(ICloudRouting? routing)
    {
        var client = new CloudClient(_identity.Origin, CloudClient.CreateHandler(), _cache, routing);
        Assert.Equal(RefreshOutcome.Ok, await client.RestoreSessionAsync("refresh-0", default));
        return client;
    }

    private Task<CloudFolderListing?> ListAsync(CloudClient client, CancellationToken ct = default) =>
        client.ListFolderAddressAsync("lib:Trip", null, 500, ct);

    private const string FolderRequest = "GET /api/folder/lib/Trip?limit=500";

    [Fact]
    public async Task AFolderPageAndAThumbnailGoToTheLocalServerWithTheBearer()
    {
        using var client = await SignedInAsync(_routes);

        var page = await ListAsync(client);
        var tile = await client.FetchImageAsync("thumb", "lib:a.CR2", default);

        Assert.Equal($"from-{_local.Port}", page!.Images.Single().Name);
        Assert.Contains($"from-{_local.Port}", await File.ReadAllTextAsync(tile!));
        Assert.Equal(
            new[] { $"{FolderRequest} Bearer token-1", "GET /api/thumb/lib/a.CR2 Bearer token-1" },
            _local.DataRequests);
        Assert.Equal(new[] { "POST /api/auth/refresh -" }, _identity.DataRequests);
    }

    [Fact]
    public async Task AnOriginalDownloadGoesToTheLocalServer()
    {
        using var client = await SignedInAsync(_routes);

        var path = await client.DownloadOriginalAsync("lib:a.CR2", 0, null, default);

        Assert.Contains($"from-{_local.Port}", await File.ReadAllTextAsync(path!));
        Assert.Equal(new[] { "GET /api/image/lib/a.CR2 Bearer token-1" }, _local.DataRequests);
    }

    [Fact]
    public async Task WithoutARouterEverythingStaysOnTheRegisteredServer()
    {
        using var client = await SignedInAsync(null);

        Assert.Equal($"from-{_identity.Port}", (await ListAsync(client))!.Images.Single().Name);
        Assert.Equal(0, _identity.ReportRequests);
        Assert.Empty(_local.DataRequests);
    }

    [Fact]
    public async Task ATokenRefreshGoesToTheRegisteredServerAndTheRetryBackToTheLocalOne()
    {
        _local.Answer = (_, _, authorization) => authorization == "Bearer token-1" ? 401 : 200;
        using var client = await SignedInAsync(_routes);

        Assert.NotNull(await ListAsync(client));

        Assert.Equal(new[] { "POST /api/auth/refresh -", "POST /api/auth/refresh -" }, _identity.DataRequests);
        Assert.Equal(new[] { $"{FolderRequest} Bearer token-1", $"{FolderRequest} Bearer token-2" }, _local.DataRequests);
    }

    [Fact]
    public async Task SigningInGoesToTheRegisteredServerEvenWhileTheLocalRouteIsInUse()
    {
        using var client = await SignedInAsync(_routes);
        await ListAsync(client);
        Assert.Single(_local.DataRequests);

        var (ok, _, _) = await client.RedeemNativeCodeAsync("code", "verifier", default);

        Assert.True(ok);
        Assert.Equal(new[] { "POST /api/auth/refresh -", "POST /api/auth/native-code/redeem -" }, _identity.DataRequests);
        Assert.Single(_local.DataRequests);
    }

    [Fact]
    public async Task ALocalServerThatStopsAnsweringIsAskedOnceThenTheRegisteredServerIsUsed()
    {
        using var client = await SignedInAsync(_routes);
        Assert.Equal($"from-{_local.Port}", (await ListAsync(client))!.Images.Single().Name);
        _local.Stop();

        Assert.Equal($"from-{_identity.Port}", (await ListAsync(client))!.Images.Single().Name);
        Assert.Equal(new[] { "POST /api/auth/refresh -", $"{FolderRequest} Bearer token-1" }, _identity.DataRequests);

        Assert.Equal($"from-{_identity.Port}", (await ListAsync(client))!.Images.Single().Name);
        Assert.Equal(3, _identity.DataRequests.Count);
        Assert.Equal(_identity.Origin, await _routes.EffectiveAsync(_identity.Origin, default));
        Assert.Equal(1, _identity.ReportRequests);
    }

    [Fact]
    public async Task ADownloadOverALocalRouteThatIsGoneFallsBackBeforeAnyByteIsRead()
    {
        using var client = await SignedInAsync(_routes);
        await ListAsync(client);
        _local.Stop();

        var path = await client.DownloadOriginalAsync("lib:a.CR2", 0, null, default);

        Assert.Contains($"from-{_identity.Port}", await File.ReadAllTextAsync(path!));
    }

    [Fact]
    public async Task AnHttpErrorFromTheLocalServerIsReportedAndNeverRetried()
    {
        _local.Answer = (_, _, _) => 500;
        using var client = await SignedInAsync(_routes);

        Assert.Null(await ListAsync(client));

        Assert.Single(_local.DataRequests);
        Assert.Equal(new[] { "POST /api/auth/refresh -" }, _identity.DataRequests);
        Assert.Equal(_local.Origin, await _routes.EffectiveAsync(_identity.Origin, default));
    }

    [Fact]
    public async Task APostThatFailsOverTheLocalRouteIsNeverResentAndTheRouteIsDropped()
    {
        using var client = await SignedInAsync(_routes);
        await ListAsync(client);
        _local.Stop();

        await Assert.ThrowsAsync<HttpRequestException>(() => client.CancelTransferJobAsync(TransferId, default));

        Assert.Equal(new[] { "POST /api/auth/refresh -" }, _identity.DataRequests);
        Assert.Equal(_identity.Origin, await _routes.EffectiveAsync(_identity.Origin, default));
    }

    [Fact]
    public async Task ACallerWhoCancelsDoesNotDropTheRouteOrAskTheRegisteredServer()
    {
        using var client = await SignedInAsync(_routes);
        await ListAsync(client);
        var hold = new TaskCompletionSource();
        _local.DataGate = hold;
        using var cancellation = new CancellationTokenSource();

        var pending = ListAsync(client, cancellation.Token);
        await RouteWait.UntilAsync(() => _local.DataRequests.Count == 2);
        cancellation.Cancel();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => pending);
        hold.SetResult();
        Assert.Equal(_local.Origin, await _routes.EffectiveAsync(_identity.Origin, default));
        Assert.Equal(new[] { "POST /api/auth/refresh -" }, _identity.DataRequests);
    }

    private sealed class FixedRoute(string route) : ICloudRouting
    {
        private readonly List<string> _dropped = new();

        public IReadOnlyList<string> Dropped { get { lock (_dropped) return _dropped.ToArray(); } }

        public Task<string> EffectiveAsync(string origin, CancellationToken ct) => Task.FromResult(route);

        public void Failed(string origin, string failed)
        {
            lock (_dropped) _dropped.Add(failed);
        }
    }

    private sealed class FailsOnTheLan(Func<CancellationToken, Task> onLan) : HttpMessageHandler
    {
        private readonly List<string> _hosts = new();

        public IReadOnlyList<string> Hosts { get { lock (_hosts) return _hosts.ToArray(); } }

        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
        {
            lock (_hosts) _hosts.Add(request.RequestUri!.Host);
            if (request.RequestUri.Host == "lan.test") await onLan(ct);
            return new HttpResponseMessage(HttpStatusCode.OK) { Content = new StringContent("[]") };
        }
    }

    [Fact]
    public async Task AConnectTimeoutOnTheLocalRouteFallsBackToTheRegisteredServerAndDropsTheRoute()
    {
        var handler = new FailsOnTheLan(_ => throw new TimeoutException("connect timed out"));
        var routing = new FixedRoute("http://lan.test:3000");
        using var client = new CloudClient("http://registered.test", handler, _cache, routing);

        Assert.NotNull(await client.GetFoldersAsync(default));

        Assert.Equal(new[] { "lan.test", "registered.test" }, handler.Hosts);
        Assert.Equal(new[] { "http://lan.test:3000" }, routing.Dropped);
    }

    [Fact]
    public async Task ARoutedRequestThatTimesOutIsNeverResentToTheRegisteredServerButTheRouteIsDropped()
    {
        var handler = new FailsOnTheLan(ct => Task.Delay(Timeout.Infinite, ct));
        var routing = new FixedRoute("http://lan.test:3000");
        using var client = new CloudClient(
            "http://registered.test", handler, _cache, routing, TimeSpan.FromMilliseconds(300));

        Assert.Null(await client.GetFoldersAsync(default));

        Assert.Equal(new[] { "lan.test" }, handler.Hosts);
        Assert.Equal(new[] { "http://lan.test:3000" }, routing.Dropped);
    }

    [Fact]
    public async Task DisposingTheClientDuringARoutedGetNeitherDropsTheRouteNorResendsOnTheDisposedClient()
    {
        var client = await SignedInAsync(_routes);
        await ListAsync(client);
        var hold = new TaskCompletionSource();
        _local.DataGate = hold;
        var pending = ListAsync(client);
        await RouteWait.UntilAsync(() => _local.DataRequests.Count == 2);

        client.Dispose();
        var outcome = await Record.ExceptionAsync(() => pending.WaitAsync(TimeSpan.FromSeconds(10)));
        hold.SetResult();

        Assert.False(outcome is ObjectDisposedException, outcome?.ToString());
        Assert.Equal(_local.Origin, await _routes.EffectiveAsync(_identity.Origin, default));
        Assert.Equal(new[] { "POST /api/auth/refresh -" }, _identity.DataRequests);
    }
}
