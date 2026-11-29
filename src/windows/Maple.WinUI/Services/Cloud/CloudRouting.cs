using System;
using System.Threading;
using System.Threading.Tasks;

namespace Maple.WinUI.Services.Cloud;

internal interface ICloudRouting
{
    Task<string> EffectiveAsync(string origin, CancellationToken ct);

    void Failed(string origin, string route);
}

internal sealed class RegisteredOnlyRouting : ICloudRouting
{
    public static readonly RegisteredOnlyRouting Instance = new();

    public Task<string> EffectiveAsync(string origin, CancellationToken ct) => Task.FromResult(origin);

    public void Failed(string origin, string route) { }
}

internal sealed record CloudRouteTiming(
    TimeSpan Wait,
    TimeSpan Debounce,
    TimeSpan ReportTimeout,
    TimeSpan ProbeTimeout)
{
    public static readonly CloudRouteTiming Default = new(
        TimeSpan.FromSeconds(5), TimeSpan.FromSeconds(1), TimeSpan.FromSeconds(3), TimeSpan.FromSeconds(1.5));
}
