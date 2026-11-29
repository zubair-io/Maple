using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Maple.WinUI.Services.Cloud;

internal sealed class LocalEndpoint
{
    private LocalEndpoint(string host, int port, string scheme)
    {
        Host = host;
        Port = port;
        Scheme = scheme;
        Origin = $"{scheme}://{(host.Contains(':') ? $"[{host}]" : host)}:{port}";
    }

    public string Host { get; }
    public int Port { get; }
    public string Scheme { get; }
    public string Origin { get; }

    public bool Matches(LocalEndpoint other) =>
        Host == other.Host && Port == other.Port && Scheme == other.Scheme;

    public static LocalEndpoint? Of(string host, int port, string scheme)
    {
        var bare = host.Trim('[', ']').ToLowerInvariant();
        var kind = scheme.ToLowerInvariant();
        var usable = kind is "http" or "https"
            && port is >= 1 and <= 65535
            && bare.Length > 0
            && !host.Any(character => char.IsWhiteSpace(character) || "/\\@?#".Contains(character));
        return usable ? new LocalEndpoint(bare, port, kind) : null;
    }
}

internal static class LocalAddressReport
{
    public static IReadOnlyList<LocalEndpoint>? Candidates(string text)
    {
        try
        {
            using var document = JsonDocument.Parse(text);
            var root = document.RootElement;
            if (root.ValueKind != JsonValueKind.Object) return null;
            if (!(root.TryGetProperty("available", out var available) && available.ValueKind == JsonValueKind.True))
                return Array.Empty<LocalEndpoint>();
            var managed = root.TryGetProperty("https", out var secure) && secure.ValueKind == JsonValueKind.Object
                ? Endpoint(secure)
                : null;
            var preferred = managed is { Scheme: "https" } ? managed : null;
            return new[] { preferred, Endpoint(root) }.OfType<LocalEndpoint>().ToArray();
        }
        catch (JsonException)
        {
            return null;
        }
    }

    private static LocalEndpoint? Endpoint(JsonElement json)
    {
        if (!(json.TryGetProperty("ip", out var ip) && ip.ValueKind == JsonValueKind.String)) return null;
        if (!(json.TryGetProperty("port", out var number)
            && number.ValueKind == JsonValueKind.Number
            && number.TryGetInt64(out var port)
            && port is >= 1 and <= 65535))
            return null;
        var scheme = json.TryGetProperty("scheme", out var kind) && kind.ValueKind == JsonValueKind.String
            ? kind.GetString()!
            : "http";
        return LocalEndpoint.Of(ip.GetString()!, (int)port, scheme);
    }
}
