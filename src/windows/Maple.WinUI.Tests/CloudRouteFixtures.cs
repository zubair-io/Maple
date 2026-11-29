using System.Net;
using System.Text;
using Xunit;

namespace Maple.WinUI.Tests;

/// <summary>An in-process Maple server: it answers the LAN report, counts how often, and logs every other request.</summary>
internal sealed class RouteNode : IDisposable
{
    private readonly ConcurrentLoopbackServer _server;
    private readonly List<string> _log = new();
    private int _reports;
    private int _answered;
    private int _refreshes;

    public RouteNode()
    {
        _server = new ConcurrentLoopbackServer(Handle);
        Port = new Uri(_server.Url).Port;
        BodyFor = _ => $$"""{"folders":[],"images":[{"name":"from-{{Port}}","address":"lib:a.CR2"}]}""";
    }

    public int Port { get; }
    public string Origin => _server.Url;

    /// <summary>Null answers the report with a 404.</summary>
    public volatile string? Report;
    public volatile TaskCompletionSource? ReportGate;
    public volatile TaskCompletionSource? DataGate;
    public volatile Func<string, string, string, int> Answer = (_, _, _) => 200;
    public volatile Func<string, string> BodyFor;

    public int ReportRequests => Volatile.Read(ref _reports);

    /// <summary>Report requests whose answer has been written, so the answer a test changes next is not racing a read.</summary>
    public int AnsweredReports => Volatile.Read(ref _answered);

    public IReadOnlyList<string> DataRequests { get { lock (_log) return _log.ToArray(); } }

    public static string Advertise(string ip, int port, string scheme, string? https = null) =>
        $$"""{"available":true,"ip":"{{ip}}","port":{{port}},"scheme":"{{scheme}}"{{(https == null ? "" : $",\"https\":{https}")}}}""";

    /// <summary>What this node says about where it can be reached: the target's own address, optionally a managed HTTPS one first.</summary>
    public static string Advertise(RouteNode target, string? https = null) =>
        Advertise("127.0.0.1", target.Port, "http", https);

    public void Stop() => _server.Dispose();

    public void Dispose() => _server.Dispose();

    private async Task Handle(HttpListenerContext context)
    {
        var path = context.Request.Url!.AbsolutePath;
        if (path == "/api/network/local-address")
        {
            Interlocked.Increment(ref _reports);
            if (ReportGate is { } gate) await gate.Task;
            var text = Report;
            await Write(context, text == null ? 404 : 200, text ?? "{}");
            Interlocked.Increment(ref _answered);
            return;
        }
        var authorization = context.Request.Headers["Authorization"] ?? "-";
        lock (_log) _log.Add($"{context.Request.HttpMethod} {context.Request.Url.PathAndQuery} {authorization}");
        if (DataGate is { } hold) await hold.Task;
        if (path == "/api/auth/refresh")
        {
            var token = Interlocked.Increment(ref _refreshes);
            await Write(context, 200, $$"""{"access_token":"token-{{token}}","refresh_token":"refresh-{{token}}"}""");
            return;
        }
        if (path == "/api/auth/native-code/redeem")
        {
            await Write(context, 200, """{"access_token":"redeemed","refresh_token":"refresh-redeemed"}""");
            return;
        }
        await Write(context, Answer(context.Request.HttpMethod, path, authorization), BodyFor(path));
    }

    private static async Task Write(HttpListenerContext context, int status, string body)
    {
        var bytes = Encoding.UTF8.GetBytes(body);
        context.Response.StatusCode = status;
        context.Response.ContentType = "application/json";
        context.Response.ContentLength64 = bytes.Length;
        await context.Response.OutputStream.WriteAsync(bytes);
    }
}

internal static class RouteWait
{
    public static async Task UntilAsync(Func<Task<bool>> condition, int timeoutMilliseconds = 10_000)
    {
        var deadline = Environment.TickCount64 + timeoutMilliseconds;
        while (!await condition())
        {
            Assert.True(Environment.TickCount64 < deadline, $"Condition not reached in {timeoutMilliseconds} ms");
            await Task.Delay(10);
        }
    }

    public static async Task UntilAsync(Func<bool> condition, int timeoutMilliseconds = 10_000)
    {
        var deadline = Environment.TickCount64 + timeoutMilliseconds;
        while (!condition())
        {
            Assert.True(Environment.TickCount64 < deadline, $"Condition not reached in {timeoutMilliseconds} ms");
            await Task.Delay(10);
        }
    }
}
