using System.Diagnostics;
using Maple.WinUI.Services.Cloud;
using Xunit;

namespace Maple.WinUI.Tests;

public sealed class CloudRoutesTests : IDisposable
{
    private static readonly CloudRouteTiming Patient = new(
        Wait: TimeSpan.FromSeconds(10),
        Debounce: TimeSpan.FromMilliseconds(50),
        ReportTimeout: TimeSpan.FromSeconds(10),
        ProbeTimeout: TimeSpan.FromSeconds(10));

    private readonly RouteNode _identity = new();
    private readonly RouteNode _local = new();
    private readonly List<CloudRoutes> _created = new();

    public void Dispose()
    {
        _created.ForEach(routes => routes.Dispose());
        _identity.Dispose();
        _local.Dispose();
    }

    private CloudRoutes Routes(
        CloudRouteTiming? timing = null,
        Func<string, TimeSpan, CancellationToken, Task<string?>>? fetch = null)
    {
        var routes = new CloudRoutes(timing ?? Patient, _ => true, fetch);
        _created.Add(routes);
        return routes;
    }

    private void AdvertiseLocal()
    {
        _identity.Report = RouteNode.Advertise(_local);
        _local.Report = RouteNode.Advertise(_local);
    }

    private static string ReportUrl(string origin) => $"{origin}/api/network/local-address";

    private sealed class Script(Dictionary<string, string?> answers)
    {
        private readonly List<(string Url, TimeSpan Timeout)> _calls = new();

        public IReadOnlyList<string> Urls { get { lock (_calls) return _calls.Select(call => call.Url).ToArray(); } }
        public IReadOnlyList<(string Url, TimeSpan Timeout)> Calls { get { lock (_calls) return _calls.ToArray(); } }

        public Task<string?> Fetch(string url, TimeSpan timeout, CancellationToken ct)
        {
            lock (_calls) _calls.Add((url, timeout));
            return Task.FromResult(answers.GetValueOrDefault(url));
        }
    }

    private static string Legacy(string ip, int port = 3000) => RouteNode.Advertise(ip, port, "http");

    [Fact]
    public async Task AServerThatEchoesItsOwnAddressBecomesTheRoute()
    {
        AdvertiseLocal();

        Assert.Equal(_local.Origin, await Routes().EffectiveAsync(_identity.Origin, default));
        Assert.Equal(1, _identity.ReportRequests);
        Assert.Equal(1, _local.ReportRequests);
    }

    [Fact]
    public async Task ACandidateWhoseEchoNamesAnotherAddressIsRejected()
    {
        _identity.Report = RouteNode.Advertise(_local);
        var echoes = new string?[]
        {
            RouteNode.Advertise("127.0.0.1", _local.Port + 1, "http"),
            RouteNode.Advertise("127.0.0.2", _local.Port, "http"),
            RouteNode.Advertise("127.0.0.1", _local.Port, "https"),
            """{"available":false}""",
            "not json",
            null,
        };
        foreach (var echo in echoes)
        {
            _local.Report = echo;
            Assert.Equal(_identity.Origin, await Routes().EffectiveAsync(_identity.Origin, default));
        }
    }

    [Fact]
    public async Task AnEchoThatListsTheAddressAmongSeveralStillConfirmsIt()
    {
        _identity.Report = RouteNode.Advertise(_local);
        _local.Report = RouteNode.Advertise(
            "127.0.0.1", _local.Port, "http", """{"ip":"nas.example","port":8443,"scheme":"https"}""");

        Assert.Equal(_local.Origin, await Routes().EffectiveAsync(_identity.Origin, default));
    }

    [Fact]
    public void HostsAreComparedWithoutBracketsAndCase()
    {
        var echoed = LocalEndpoint.Of("[FE80::1]", 8443, "HTTPS")!;

        Assert.True(echoed.Matches(LocalEndpoint.Of("fe80::1", 8443, "https")!));
        Assert.False(echoed.Matches(LocalEndpoint.Of("fe80::1", 8444, "https")!));
        Assert.False(echoed.Matches(LocalEndpoint.Of("fe80::1", 8443, "http")!));
        Assert.Equal("https://[fe80::1]:8443", echoed.Origin);
        Assert.True(LocalEndpoint.Of("Nas.Example", 443, "https")!.Matches(LocalEndpoint.Of("nas.example", 443, "https")!));
    }

    [Fact]
    public void ReportParsingKeepsTheManagedAddressFirstAndDropsUnusableOnes()
    {
        var both = RouteNode.Advertise("10.0.0.5", 3000, "http", """{"ip":"nas.example","port":8443,"scheme":"https"}""");
        Assert.Equal(
            new[] { "https://nas.example:8443", "http://10.0.0.5:3000" },
            LocalAddressReport.Candidates(both)!.Select(candidate => candidate.Origin));

        var insecureManaged = RouteNode.Advertise("10.0.0.5", 3000, "http", """{"ip":"nas","port":8443,"scheme":"http"}""");
        Assert.Equal(
            new[] { "http://10.0.0.5:3000" },
            LocalAddressReport.Candidates(insecureManaged)!.Select(candidate => candidate.Origin));
        Assert.Empty(LocalAddressReport.Candidates("""{"available":false,"ip":"10.0.0.5","port":1}""")!);
        Assert.Null(LocalAddressReport.Candidates("<html>"));
        foreach (var unusable in new[] { "a/b", "a\\b", "a@b", "a b", "a?b", "", "a#b" })
            Assert.Null(LocalEndpoint.Of(unusable, 80, "http"));
        Assert.Null(LocalEndpoint.Of("a", 0, "http"));
        Assert.Null(LocalEndpoint.Of("a", 65536, "http"));
        Assert.Null(LocalEndpoint.Of("a", 80, "ftp"));
    }

    [Theory]
    [InlineData("3000", "http://10.0.0.5:3000")]
    [InlineData("4294967376", null)]
    [InlineData("80.9", null)]
    [InlineData("0", null)]
    [InlineData("65536", null)]
    [InlineData("\"3000\"", null)]
    public void APortIsAcceptedOnlyAsAnIntegerInTheValidRange(string port, string? origin)
    {
        var report = $$"""{"available":true,"ip":"10.0.0.5","port":{{port}},"scheme":"http"}""";

        Assert.Equal(
            origin == null ? Array.Empty<string>() : new[] { origin },
            LocalAddressReport.Candidates(report)!.Select(candidate => candidate.Origin));
    }

    [Fact]
    public async Task AnHttpsRegistrationNeverTakesAnHttpCandidate()
    {
        const string origin = "https://maple.example";
        var legacyOnly = Legacy("10.0.0.5");
        var offeredOnlyHttp = new Script(new()
        {
            [ReportUrl(origin)] = legacyOnly,
            [ReportUrl("http://10.0.0.5:3000")] = legacyOnly,
        });

        Assert.Equal(origin, await Routes(fetch: offeredOnlyHttp.Fetch).EffectiveAsync(origin, default));
        Assert.Equal(new[] { ReportUrl(origin) }, offeredOnlyHttp.Urls);

        var withManaged = RouteNode.Advertise(
            "10.0.0.5", 3000, "http", """{"ip":"nas.example","port":8443,"scheme":"https"}""");
        var secure = new Script(new()
        {
            [ReportUrl(origin)] = withManaged,
            [ReportUrl("https://nas.example:8443")] = withManaged,
        });

        Assert.Equal("https://nas.example:8443", await Routes(fetch: secure.Fetch).EffectiveAsync(origin, default));
    }

    [Fact]
    public async Task AnHttpRegistrationMayUseTheLegacyAddress()
    {
        const string origin = "http://maple.lan:3000";
        var script = new Script(new()
        {
            [ReportUrl(origin)] = Legacy("10.0.0.5"),
            [ReportUrl("http://10.0.0.5:3000")] = Legacy("10.0.0.5"),
        });

        Assert.Equal("http://10.0.0.5:3000", await Routes(fetch: script.Fetch).EffectiveAsync(origin, default));
    }

    [Fact]
    public async Task CandidatesAreProbedInOrderAndTheSecondOnlyWhenTheFirstDoesNotAnswer()
    {
        const string origin = "http://maple.lan:3000";
        var both = RouteNode.Advertise("10.0.0.5", 3000, "http", """{"ip":"nas.example","port":8443,"scheme":"https"}""");
        var managedUrl = ReportUrl("https://nas.example:8443");
        var legacyUrl = ReportUrl("http://10.0.0.5:3000");

        var firstAnswers = new Script(new() { [ReportUrl(origin)] = both, [managedUrl] = both, [legacyUrl] = both });
        Assert.Equal("https://nas.example:8443", await Routes(fetch: firstAnswers.Fetch).EffectiveAsync(origin, default));
        Assert.Equal(new[] { ReportUrl(origin), managedUrl }, firstAnswers.Urls);

        var firstSilent = new Script(new() { [ReportUrl(origin)] = both, [legacyUrl] = both });
        Assert.Equal("http://10.0.0.5:3000", await Routes(fetch: firstSilent.Fetch).EffectiveAsync(origin, default));
        Assert.Equal(new[] { ReportUrl(origin), managedUrl, legacyUrl }, firstSilent.Urls);
    }

    [Fact]
    public async Task TheReportAndEachProbeUseTheirOwnTimeouts()
    {
        const string origin = "http://maple.lan:3000";
        var script = new Script(new()
        {
            [ReportUrl(origin)] = Legacy("10.0.0.5"),
            [ReportUrl("http://10.0.0.5:3000")] = Legacy("10.0.0.5"),
        });

        await Routes(CloudRouteTiming.Default, script.Fetch).EffectiveAsync(origin, default);

        Assert.Equal(
            new[]
            {
                (ReportUrl(origin), TimeSpan.FromSeconds(3)),
                (ReportUrl("http://10.0.0.5:3000"), TimeSpan.FromSeconds(1.5)),
            },
            script.Calls);
    }

    [Fact]
    public async Task ConcurrentFirstRequestsShareOneReportFetchAndOneProbe()
    {
        AdvertiseLocal();
        var gate = new TaskCompletionSource();
        _identity.ReportGate = gate;
        var routes = Routes();

        var answers = Enumerable.Range(0, 4).Select(_ => routes.EffectiveAsync(_identity.Origin, default)).ToArray();
        await RouteWait.UntilAsync(() => _identity.ReportRequests >= 1);
        gate.SetResult();

        Assert.All(await Task.WhenAll(answers), origin => Assert.Equal(_local.Origin, origin));
        Assert.Equal(1, _identity.ReportRequests);
        Assert.Equal(1, _local.ReportRequests);
    }

    [Fact]
    public async Task ARecheckKeepsAWorkingRouteAndDropsOnlyOneThatStopsAnswering()
    {
        AdvertiseLocal();
        var routes = Routes();
        Assert.Equal(_local.Origin, await routes.EffectiveAsync(_identity.Origin, default));

        routes.NetworkChanged();
        await RouteWait.UntilAsync(() => routes.Rechecks == 1);
        Assert.Equal(1, _identity.ReportRequests);
        Assert.Equal(_local.Origin, await routes.EffectiveAsync(_identity.Origin, default));

        _local.Report = null;
        routes.NetworkChanged();
        await RouteWait.UntilAsync(() => _identity.AnsweredReports == 2 && _local.AnsweredReports == 4);
        await RouteWait.UntilAsync(async () => await routes.EffectiveAsync(_identity.Origin, default) == _identity.Origin);

        _local.Report = RouteNode.Advertise(_local);
        routes.NetworkChanged();
        await RouteWait.UntilAsync(async () => await routes.EffectiveAsync(_identity.Origin, default) == _local.Origin);
        Assert.Equal(3, _identity.ReportRequests);
    }

    [Fact]
    public async Task ARecheckFindsARouteForAServerThatHadNone()
    {
        _identity.Report = null;
        var routes = Routes();
        Assert.Equal(_identity.Origin, await routes.EffectiveAsync(_identity.Origin, default));

        AdvertiseLocal();
        routes.NetworkChanged();

        await RouteWait.UntilAsync(async () => await routes.EffectiveAsync(_identity.Origin, default) == _local.Origin);
    }

    [Fact]
    public async Task WithoutAReportTheRegisteredAddressIsUsedAndTheFailureIsRemembered()
    {
        _identity.Report = null;
        var routes = Routes();

        Assert.Equal(_identity.Origin, await routes.EffectiveAsync(_identity.Origin, default));
        Assert.Equal(_identity.Origin, await routes.EffectiveAsync(_identity.Origin, default));
        Assert.Equal(1, _identity.ReportRequests);
        Assert.Equal(0, _local.ReportRequests);
    }

    [Fact]
    public async Task TheFirstRequestWaitsOnlyForTheBoundAndLaterOnesDoNotWaitAgain()
    {
        AdvertiseLocal();
        var gate = new TaskCompletionSource();
        _identity.ReportGate = gate;
        var routes = Routes(Patient with { Wait = TimeSpan.FromMilliseconds(5000), ReportTimeout = TimeSpan.FromSeconds(60) });

        Assert.Equal(_identity.Origin, await routes.EffectiveAsync(_identity.Origin, default));

        var second = Stopwatch.StartNew();
        Assert.Equal(_identity.Origin, await routes.EffectiveAsync(_identity.Origin, default));
        Assert.True(second.ElapsedMilliseconds < 2500, $"waited {second.ElapsedMilliseconds} ms");
        Assert.Equal(1, _identity.ReportRequests);

        gate.SetResult();
        await RouteWait.UntilAsync(async () => await routes.EffectiveAsync(_identity.Origin, default) == _local.Origin);
    }

    [Fact]
    public async Task AServerOnThisMachineIsNeverRouted()
    {
        var script = new Script(new());
        var real = new CloudRoutes(fetch: script.Fetch);
        _created.Add(real);

        foreach (var origin in new[] { "http://localhost:3000", "http://127.0.0.1:3000", "http://127.0.0.2:3000", "http://[::1]:3000" })
            Assert.Equal(origin, await real.EffectiveAsync(origin, default));
        Assert.Empty(script.Urls);

        Assert.Equal("http://maple.lan:3000", await real.EffectiveAsync("http://maple.lan:3000", default));
        Assert.Equal(new[] { ReportUrl("http://maple.lan:3000") }, script.Urls);
    }

    [Fact]
    public async Task ANetworkChangeDuringAResolveMakesItsAnswerStaleAndOnlyTheLastResolveIsPublished()
    {
        const string origin = "http://maple.lan:3000";
        var probing = new TaskCompletionSource();
        var release = new TaskCompletionSource();
        var reports = 0;
        var routes = Routes(fetch: async (url, _, _) =>
        {
            if (url == ReportUrl(origin)) return Legacy(Interlocked.Increment(ref reports) == 1 ? "10.0.0.5" : "10.0.0.6");
            if (url == ReportUrl("http://10.0.0.6:3000")) return Legacy("10.0.0.6");
            if (url != ReportUrl("http://10.0.0.5:3000")) return null;
            probing.SetResult();
            await release.Task;
            return null;
        });

        var answer = routes.EffectiveAsync(origin, default);
        await probing.Task.WaitAsync(TimeSpan.FromSeconds(10));
        routes.NetworkChanged();
        await RouteWait.UntilAsync(() => routes.Rechecks >= 1);
        release.SetResult();

        Assert.Equal("http://10.0.0.6:3000", await answer);
        Assert.Equal(2, reports);
        Assert.Equal("http://10.0.0.6:3000", await routes.EffectiveAsync(origin, default));
    }

    [Fact]
    public async Task AResolveThatThrowsStillSettlesSoALaterRecheckCanResolve()
    {
        const string origin = "http://maple.lan:3000";
        var reports = 0;
        var routes = Routes(fetch: (url, _, _) =>
            url == ReportUrl(origin) && Interlocked.Increment(ref reports) == 1
                ? throw new InvalidOperationException("fetch died")
                : Task.FromResult<string?>(Legacy("10.0.0.5")));

        Assert.Equal(origin, await routes.EffectiveAsync(origin, default));
        routes.NetworkChanged();

        await RouteWait.UntilAsync(async () => await routes.EffectiveAsync(origin, default) == "http://10.0.0.5:3000");
        Assert.Equal(2, reports);
    }

    [Fact]
    public async Task NetworkEventsCloserThanTheDebounceDoNotStarveTheRecheck()
    {
        const string origin = "http://maple.lan:3000";
        var script = new Script(new()
        {
            [ReportUrl(origin)] = Legacy("10.0.0.5"),
            [ReportUrl("http://10.0.0.5:3000")] = Legacy("10.0.0.5"),
        });
        var routes = Routes(Patient with { Debounce = TimeSpan.FromMilliseconds(200) }, script.Fetch);
        await routes.EffectiveAsync(origin, default);

        var deadline = Environment.TickCount64 + 5_000;
        while (routes.Rechecks == 0 && Environment.TickCount64 < deadline)
        {
            routes.NetworkChanged();
            await Task.Delay(50);
        }

        Assert.True(routes.Rechecks >= 1, "no re-check ran while network events kept arriving");
    }
}
