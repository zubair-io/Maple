using System.Runtime.CompilerServices;
using Maple.WinUI.Models;
using Maple.WinUI.Services;
using Xunit;

namespace Maple.WinUI.Tests;

public class ProfileLutNativeTests
{
    [NativeLutFact]
    public void ProductionCpuSamplerUsesAllSixTetrahedraAndPreservesAlpha()
    {
        RuntimeHelpers.RunClassConstructor(typeof(RawFfiLayoutTests).TypeHandle);
        var lut = new float[24];
        lut[21] = 1; lut[22] = 0.5f; lut[23] = 0.25f;
        foreach (var rgb in new[]
        {
            new[] { 0.8f, 0.5f, 0.2f }, new[] { 0.8f, 0.2f, 0.5f },
            new[] { 0.5f, 0.2f, 0.8f }, new[] { 0.5f, 0.8f, 0.2f },
            new[] { 0.2f, 0.8f, 0.5f }, new[] { 0.2f, 0.5f, 0.8f },
        })
        {
            var rgba = new[] { rgb[0], rgb[1], rgb[2], 0.37f };
            RenderEngine.ApplyDisplayLut(rgba, rgba.Length, lut, 2);
            Assert.Equal(new[] { 0.2f, 0.1f, 0.05f, 0.37f }, rgba);
        }
    }

    [NativeLutFact]
    public void RichnessActsOnTheProfileColorAndPreservesAlpha()
    {
        RuntimeHelpers.RunClassConstructor(typeof(RawFfiLayoutTests).TypeHandle);
        // A constant LUT removes any input colour, so only post-profile
        // processing can change the red/blue difference from 0.2.
        var lut = Enumerable.Repeat(new[] { 0.6f, 0.5f, 0.4f }, 8).SelectMany(p => p).ToArray();
        foreach (var (value, expected) in new[] { (-100f, .08f), (0f, .2f), (100f, .32f) })
        {
            var rgba = new[] { .5f, .5f, .5f, .37f };
            RenderEngine.ApplyDisplayLut(rgba, rgba.Length, lut, 2, value);
            Assert.Equal(expected, rgba[0] - rgba[2], 5);
            Assert.Equal(.37f, rgba[3]);
        }
    }

    [NativeLutFact]
    public void RawTickAppliesRichnessExactlyOnceWithOrWithoutAnIdentityAutoProfile()
    {
        RuntimeHelpers.RunClassConstructor(typeof(RawFfiLayoutTests).TypeHandle);
        var path = Path.Combine(AppContext.BaseDirectory, "Fixtures", "source.dng");
        var model = new AdjustmentState { Profile = ProfileMode.Neutral };
        var image = RenderEngine.Decode(path, model, 96, RefineDecodeQuality.Preview, IntPtr.Zero);
        var output = new byte[image.Width * image.Height * 4];
        float[]? scratch = null;
        RenderEngine.RenderTick(image, model, ref scratch, output);
        var baseline = output.ToArray();
        model.Richness = -100;
        RenderEngine.RenderTick(image, model, ref scratch, output);
        Assert.False(baseline.SequenceEqual(output));
        var muted = scratch!.ToArray();
        image.DisplayLutN = 2;
        image.DisplayLut = [0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 0,
                            0, 0, 1, 1, 0, 1, 0, 1, 1, 1, 1, 1];
        RenderEngine.RenderTick(image, model, ref scratch, output);
        Assert.InRange(muted.Zip(scratch!, (a, b) => Math.Abs(a - b)).Max(), 0f, 1e-5f);
    }

    [NativeLutFact]
    public void InvalidGridFailsWithoutChangingPixels()
    {
        RuntimeHelpers.RunClassConstructor(typeof(RawFfiLayoutTests).TypeHandle);
        var rgba = new[] { 0.8f, 0.5f, 0.2f, 0.37f };
        var original = (float[])rgba.Clone();
        Assert.Throws<InvalidOperationException>(() =>
            RenderEngine.ApplyDisplayLut(rgba, rgba.Length, new float[23], 2));
        Assert.Equal(original, rgba);
    }

    [Fact]
    public void InvalidHostLengthsAreRejectedBeforeNativeMemoryAccess()
    {
        var rgba = new float[4];
        foreach (var count in new[] { -1, 3, 8 })
            Assert.Throws<ArgumentOutOfRangeException>(() =>
                RenderEngine.ApplyDisplayLut(rgba, count, new float[24], 2));
        RenderEngine.ApplyDisplayLut(rgba, 0, Array.Empty<float>(), 0);
    }

    private sealed class NativeLutFactAttribute : FactAttribute
    {
        public NativeLutFactAttribute()
        {
            if (string.IsNullOrEmpty(Environment.GetEnvironmentVariable("MAPLE_RAW_FFI_DLL")))
                Skip = "Requires the built shared-core DLL for production LUT sampling.";
        }
    }
}
