using Maple.WinUI.Models;
using Maple.WinUI.Native;
using Maple.WinUI.Services;
using Maple.WinUI.Services.Xmp;
using Xunit;

namespace Maple.WinUI.Tests;

public sealed class RichnessTests
{
    [Theory]
    [InlineData(-100f)]
    [InlineData(0f)]
    [InlineData(100f)]
    public void BothRenderersReceiveSliderUnitsWithoutInvalidatingTheDecodedBase(float value)
    {
        var state = new AdjustmentState { Richness = value };
        var image = new DecodedImage
        {
            Pixels = new float[4], Width = 1, Height = 1,
            NoiseProfile = [], Iso = 100, AeGain = 1, WhitesAnchorEv = 0,
            DecodedTemperature = 6500, DecodedTint = 0,
        };
        Assert.False(RenderEngine.DecodeInputsChanged(new(), state));
        Assert.Equal(0, RenderEngine.StripChainStages(state).Richness);
        Assert.Equal(value, MapleAdjustmentParams.From(state, 6500, 0, 100, 0).richness);
        Assert.Equal(value, MapleGpuLiveParams.From(state, image).richness);
    }

    [Theory]
    [InlineData(-0.125, "-0.13")]
    [InlineData(0.125, "0.13")]
    [InlineData(-0.005, "-0.01")]
    [InlineData(0.005, "0.01")]
    [InlineData(-0.004, null)]
    [InlineData(0.004, null)]
    public void SignedTiesRoundOutwardAndWireZeroIsOmitted(double value, string? expected)
    {
        var directory = Directory.CreateTempSubdirectory();
        try
        {
            var path = Path.Combine(directory.FullName, "photo.dng");
            SidecarStore.Save(path, new() { Adjustments = new() { Richness = value, Saturation = -.125 } });
            var xml = File.ReadAllText(SidecarStore.SidecarPathFor(path));
            Assert.Contains("crs:Saturation=\"-0.12\"", xml);
            if (expected == null) Assert.DoesNotContain("papp:Richness", xml);
            else Assert.Contains($"papp:Richness=\"{expected}\"", xml);
        }
        finally
        {
            directory.Delete(recursive: true);
        }
    }

    [Fact]
    public void ColorTransferAndPresetResetRoundTripThroughTheSidecar()
    {
        var directory = Directory.CreateTempSubdirectory();
        try
        {
            var path = Path.Combine(directory.FullName, "photo.dng");
            var source = new AdjustmentState { Richness = -75 };
            var preset = AdjustmentFieldBridge.Capture(source);
            Assert.Equal(-75, preset["richness"].GetDouble());
            var target = new XmpSidecarDocument { Adjustments = new() { Exposure = 1, Richness = 25 } };
            var copy = AdjustmentTransfer.Build(new(source, 5, null), new[] { "color" });
            AdjustmentTransfer.Apply(target, copy);
            SidecarStore.Save(path, target);
            var saved = SidecarStore.Load(path)!;
            Assert.Equal(-75, saved.Adjustments.Richness);
            Assert.Equal(1, saved.Adjustments.Exposure);
            var sidecar = SidecarStore.SidecarPathFor(path);
            Assert.Contains("papp:Richness=\"-75\"", File.ReadAllText(sidecar));

            saved.Adjustments = AdjustmentFieldBridge.Reset(saved.Adjustments, preset).State;
            SidecarStore.Save(path, saved);
            Assert.DoesNotContain("papp:Richness", File.ReadAllText(sidecar));
            Assert.Equal(0, SidecarStore.Load(path)!.Adjustments.Richness);
        }
        finally
        {
            directory.Delete(recursive: true);
        }
    }
}
