using System;
using System.Collections.Generic;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Net.NetworkInformation;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;

namespace Maple.WinUI.Services.Cloud;

/// <summary>Prefers a server's LAN address over its registered URL while this PC is on the same network.
/// An HTTPS registration only accepts HTTPS candidates, so tokens and photos never leave TLS.
/// State is shared by every client in the process; any failure means the registered URL.</summary>
internal sealed class CloudRoutes : ICloudRouting, IDisposable
{
    private const int ReportLimit = 64 * 1024;

    private sealed class Server
    {
        public LocalEndpoint? Route;
        public bool Settled;
        public TaskCompletionSource<LocalEndpoint?>? Resolving;
        public bool NetworkChangedWhileResolving;
    }

    private readonly CloudRouteTiming _timing;
    private readonly Func<string, bool> _eligible;
    private readonly Func<string, TimeSpan, CancellationToken, Task<string?>> _fetch;
    private readonly object _gate = new();
    private readonly Dictionary<string, Server> _servers = new();
    private readonly CancellationTokenSource _lifetime = new();
    private readonly Timer _debounce;
    private int _rechecks;
    private bool _recheckPending;
    private bool _disposed;

    internal CloudRoutes(
        CloudRouteTiming? timing = null,
        Func<string, bool>? eligible = null,
        Func<string, TimeSpan, CancellationToken, Task<string?>>? fetch = null)
    {
        _timing = timing ?? CloudRouteTiming.Default;
        _eligible = eligible ?? (origin => !IsOnThisMachine(origin));
        _fetch = fetch ?? HttpGetAsync;
        _debounce = new Timer(_ => RecheckKnownOrigins());
    }

    private static readonly Lazy<CloudRoutes> SharedInstance = new(() =>
    {
        var routes = new CloudRoutes();
        try
        {
            NetworkChange.NetworkAddressChanged += (_, _) => routes.NetworkChanged();
            NetworkChange.NetworkAvailabilityChanged += (_, _) => routes.NetworkChanged();
        }
        catch (Exception failure)
        {
            DiagLog.Write($"[cloud] network change events unavailable: {failure.Message}");
        }
        return routes;
    });

    /// <summary>The one resolver of this process, re-checked whenever the network changes.</summary>
    public static CloudRoutes Shared => SharedInstance.Value;

    internal int Rechecks => Volatile.Read(ref _rechecks);

    public async Task<string> EffectiveAsync(string origin, CancellationToken ct)
    {
        if (!_eligible(origin)) return origin;
        Task<LocalEndpoint?> pending;
        lock (_gate)
        {
            if (!_servers.TryGetValue(origin, out var server)) _servers[origin] = server = new Server();
            if (server.Route is { } route) return route.Origin;
            if (server.Settled) return origin;
            pending = (server.Resolving ?? Start(origin, server)).Task;
        }
        try
        {
            var winner = await pending.WaitAsync(_timing.Wait, ct);
            return winner?.Origin ?? origin;
        }
        catch (TimeoutException)
        {
            lock (_gate) _servers[origin].Settled = true;
            return origin;
        }
    }

    public void Failed(string origin, string route)
    {
        lock (_gate)
        {
            if (!_servers.TryGetValue(origin, out var server) || server.Route?.Origin != route) return;
            server.Route = null;
        }
        NetworkChanged();
    }

    public void NetworkChanged()
    {
        lock (_gate)
        {
            if (_disposed || _recheckPending) return;
            _recheckPending = true;
            _debounce.Change(_timing.Debounce, Timeout.InfiniteTimeSpan);
        }
    }

    public void Dispose()
    {
        lock (_gate) _disposed = true;
        _lifetime.Cancel();
        _debounce.Dispose();
    }

    private void RecheckKnownOrigins()
    {
        string[] origins;
        lock (_gate)
        {
            _recheckPending = false;
            origins = _servers.Keys.ToArray();
        }
        foreach (var origin in origins) _ = Task.Run(() => RecheckAsync(origin));
    }

    // A route that still answers is kept; only a dead one is dropped for a full resolve.
    private async Task RecheckAsync(string origin)
    {
        try
        {
            LocalEndpoint? working;
            lock (_gate) working = _servers.TryGetValue(origin, out var known) ? known.Route : null;
            if (working != null && await ConfirmsAsync(working, _timing.ProbeTimeout)) return;
            lock (_gate)
            {
                if (!_servers.TryGetValue(origin, out var server)) return;
                if (server.Resolving != null)
                {
                    server.NetworkChangedWhileResolving = true;
                    return;
                }
                if (!ReferenceEquals(server.Route, working)) return;
                server.Route = null;
                server.Settled = true;
                Start(origin, server);
            }
        }
        catch (Exception)
        {
        }
        finally
        {
            Interlocked.Increment(ref _rechecks);
        }
    }

    private TaskCompletionSource<LocalEndpoint?> Start(string origin, Server server)
    {
        var done = new TaskCompletionSource<LocalEndpoint?>(TaskCreationOptions.RunContinuationsAsynchronously);
        server.Resolving = done;
        _ = Task.Run(() => ResolveUntilCurrentAsync(origin, server, done));
        return done;
    }

    // The stale check and the publication share one lock hold, so a network change cannot fall between them.
    private async Task ResolveUntilCurrentAsync(string origin, Server server, TaskCompletionSource<LocalEndpoint?> done)
    {
        LocalEndpoint? winner = null;
        try
        {
            while (true)
            {
                winner = await ResolveAsync(origin);
                lock (_gate)
                {
                    if (!server.NetworkChangedWhileResolving)
                    {
                        Settle(server, winner);
                        break;
                    }
                    server.NetworkChangedWhileResolving = false;
                }
            }
        }
        catch (Exception)
        {
            winner = null;
            lock (_gate) Settle(server, null);
        }
        done.TrySetResult(winner);
    }

    private static void Settle(Server server, LocalEndpoint? winner)
    {
        server.Route = winner;
        server.Settled = true;
        server.Resolving = null;
        server.NetworkChangedWhileResolving = false;
    }

    private async Task<LocalEndpoint?> ResolveAsync(string origin)
    {
        var report = await ReportAsync(origin, _timing.ReportTimeout);
        if (report == null) return null;
        var secureOnly = origin.StartsWith("https://", StringComparison.OrdinalIgnoreCase);
        foreach (var candidate in report.Where(candidate => !secureOnly || candidate.Scheme == "https"))
            if (await ConfirmsAsync(candidate, _timing.ProbeTimeout)) return candidate;
        return null;
    }

    // Only a server that echoes the same address back proves the candidate is this Maple server.
    private async Task<bool> ConfirmsAsync(LocalEndpoint endpoint, TimeSpan timeout) =>
        (await ReportAsync(endpoint.Origin, timeout))?.Any(endpoint.Matches) == true;

    private async Task<IReadOnlyList<LocalEndpoint>?> ReportAsync(string origin, TimeSpan timeout)
    {
        var text = await _fetch($"{origin}/api/network/local-address", timeout, _lifetime.Token);
        return text == null ? null : LocalAddressReport.Candidates(text);
    }

    private static readonly HttpClient ReportClient = new(new SocketsHttpHandler { AllowAutoRedirect = false })
    {
        Timeout = Timeout.InfiniteTimeSpan,
    };

    private static async Task<string?> HttpGetAsync(string url, TimeSpan timeout, CancellationToken ct)
    {
        try
        {
            using var bounded = CancellationTokenSource.CreateLinkedTokenSource(ct);
            bounded.CancelAfter(timeout);
            using var response = await ReportClient.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, bounded.Token);
            if (response.StatusCode != HttpStatusCode.OK) return null;
            await using var body = await response.Content.ReadAsStreamAsync(bounded.Token);
            return await ReadBoundedAsync(body, bounded.Token);
        }
        catch (Exception)
        {
            return null;
        }
    }

    private static async Task<string?> ReadBoundedAsync(System.IO.Stream input, CancellationToken ct)
    {
        using var output = new System.IO.MemoryStream();
        var buffer = new byte[4096];
        while (true)
        {
            var count = await input.ReadAsync(buffer, ct);
            if (count == 0) return Encoding.UTF8.GetString(output.GetBuffer(), 0, (int)output.Length);
            if (output.Length + count > ReportLimit) return null;
            output.Write(buffer, 0, count);
        }
    }

    private static readonly Regex LoopbackV4 = new(@"^127(\.\d{1,3}){3}$");

    // A server on this PC has no LAN address worth preferring.
    private static bool IsOnThisMachine(string origin) =>
        Uri.TryCreate(origin, UriKind.Absolute, out var uri)
        && uri.Host.ToLowerInvariant() is var host
        && (host is "localhost" or "[::1]" || LoopbackV4.IsMatch(host));
}
