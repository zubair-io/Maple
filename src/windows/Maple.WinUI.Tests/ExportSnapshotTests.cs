using Maple.WinUI.Models;
using Maple.WinUI.Services.Export;
using Maple.WinUI.Services.Xmp;
using Xunit;

namespace Maple.WinUI.Tests;

public sealed class ExportSnapshotTests
{
    [Fact]
    public void Broken_sidecar_is_not_exported_as_default_edits()
    {
        Assert.Throws<InvalidDataException>(() => ExportSnapshot.Serialize("<broken"));
    }

    [Fact]
    public void Active_snapshot_keeps_unsaved_edits_and_passthrough_without_mutating_source()
    {
        var source = new XmpSidecarDocument();
        source.PassthroughNamespaces.Add(new("custom", "urn:export-test"));
        source.PassthroughAttributes.Add(new("custom:delivery", "retain"));
        source.Adjustments.Exposure = 0.25f;
        var xml = XmpWriter.Serialize(source);
        var active = source.Adjustments.Clone();
        active.Exposure = 1.75f;
        var frozen = ExportSnapshot.Serialize(xml, active);
        active.Exposure = -1;
        var reopened = XmpParser.Parse(frozen)!;
        Assert.Equal(1.75f, reopened.Adjustments.Exposure);
        Assert.Contains(reopened.PassthroughAttributes, a => a.Name == "custom:delivery" && a.Value == "retain");
        Assert.Equal(0.25f, XmpParser.Parse(xml)!.Adjustments.Exposure);
    }

    [Fact]
    public void Active_snapshot_applies_pending_brush_reset_and_undo_to_passthrough()
    {
        var source = XmpParser.Parse(XmpLayerOrderTests.AppleInterleaved(XmpLayerOrderTests.ModelIndexes))!;
        var restore = XmpBrushCorrections.PassthroughContainers(source)!;

        var reset = ExportSnapshot.Serialize(XmpWriter.Serialize(source), new AdjustmentState(),
            discardBrushCorrections: true);
        Assert.DoesNotContain("<papp:BrushCorrections", reset);

        var undone = ExportSnapshot.Serialize(reset, source.Adjustments,
            restoreBrushCorrections: restore);
        Assert.Contains("<papp:BrushCorrections", undone);
        Assert.Single(XmpParser.Parse(undone)!.Adjustments.LocalAdjustments,
            layer => layer.Mask is Maple.WinUI.Models.BrushMask);
    }
}
