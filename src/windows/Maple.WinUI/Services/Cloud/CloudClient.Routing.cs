using System;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Net.Sockets;
using System.Threading;
using System.Threading.Tasks;

namespace Maple.WinUI.Services.Cloud;

/// <summary>Data requests (everything sent with the bearer) go to the server's LAN address when
/// <see cref="ICloudRouting"/> has one; sign-in, token refresh and the health probe always use the
/// registered URL, which also stays the identity of every cache key.</summary>
public sealed partial class CloudClient
{
    private static readonly HttpRequestOptionsKey<bool> RoutedRequest = new("maple.cloud.routed");
    private static readonly TimeSpan RoutedConnectTimeout = TimeSpan.FromSeconds(3);

    // SocketsHttpHandler sends no Accept-Encoding unless AutomaticDecompression is set.
    internal static SocketsHttpHandler CreateHandler() => new()
    {
        CookieContainer = new CookieContainer(),
        UseCookies = true,
        AutomaticDecompression = DecompressionMethods.All,
        ConnectCallback = ConnectAsync,
    };

    // A LAN address that does not answer must not hold a request for the registered URL's connect time.
    private static async ValueTask<Stream> ConnectAsync(SocketsHttpConnectionContext context, CancellationToken ct)
    {
        var routed = context.InitialRequestMessage?.Options.TryGetValue(RoutedRequest, out var value) == true && value;
        using var bounded = CancellationTokenSource.CreateLinkedTokenSource(ct);
        if (routed) bounded.CancelAfter(RoutedConnectTimeout);
        var socket = new Socket(SocketType.Stream, ProtocolType.Tcp) { NoDelay = true };
        try
        {
            await socket.ConnectAsync(context.DnsEndPoint, bounded.Token);
            return new NetworkStream(socket, ownsSocket: true);
        }
        catch (OperationCanceledException) when (!ct.IsCancellationRequested)
        {
            socket.Dispose();
            throw new TimeoutException($"Connecting to {context.DnsEndPoint.Host} timed out.");
        }
        catch
        {
            socket.Dispose();
            throw;
        }
    }

    // A failure before any status is read drops the route, and a GET or HEAD that could not connect is asked once
    // more of the registered server. Other methods, and a request that timed out, are never resent.
    private async Task<HttpResponseMessage> SendDataAsync(
        Func<HttpRequestMessage> makeRequest, HttpCompletionOption completion, CancellationToken ct)
    {
        var route = await _routing.EffectiveAsync(ServerUrl, ct);
        if (route == ServerUrl)
            return await _http.SendAsync(Authorized(makeRequest()), completion, ct);

        var routed = Authorized(makeRequest());
        var method = routed.Method;
        routed.RequestUri = new Uri(new Uri(route + "/"), routed.RequestUri);
        routed.Options.Set(RoutedRequest, true);
        HttpResponseMessage response;
        try
        {
            response = await _http.SendAsync(routed, HttpCompletionOption.ResponseHeadersRead, ct);
        }
        catch (Exception failure) when (
            !_disposed
                && !ct.IsCancellationRequested
                && failure is HttpRequestException or IOException or TimeoutException or OperationCanceledException)
        {
            DiagLog.Write($"[cloud] {method} {route} unreachable: {failure.Message}");
            _routing.Failed(ServerUrl, route);
            if (failure is OperationCanceledException || (method != HttpMethod.Get && method != HttpMethod.Head)) throw;
            return await _http.SendAsync(Authorized(makeRequest()), completion, ct);
        }
        return completion == HttpCompletionOption.ResponseHeadersRead ? response : await BufferedAsync(response, ct);
    }

    private async Task<HttpResponseMessage> BufferedAsync(HttpResponseMessage response, CancellationToken ct)
    {
        try
        {
            using var bounded = CancellationTokenSource.CreateLinkedTokenSource(ct);
            bounded.CancelAfter(_http.Timeout);
            await response.Content.LoadIntoBufferAsync(_http.MaxResponseContentBufferSize).WaitAsync(bounded.Token);
            return response;
        }
        catch
        {
            response.Dispose();
            throw;
        }
    }

    private HttpRequestMessage Authorized(HttpRequestMessage request)
    {
        if (_accessToken != null)
            request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", _accessToken);
        return request;
    }
}
