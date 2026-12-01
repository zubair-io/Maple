using System.IO;
using Maple.WinUI.Models;
using Maple.WinUI.Services.Xmp;

namespace Maple.WinUI.Services.Export;

public static class ExportSnapshot
{
    public static string Serialize(string? xml, AdjustmentState? activeModel = null,
        bool discardBrushCorrections = false,
        BrushCorrectionRestoreSnapshot? restoreBrushCorrections = null)
    {
        var document = xml == null ? new XmpSidecarDocument() : XmpParser.Parse(xml)
            ?? throw new InvalidDataException("Cannot parse the photo's XMP sidecar. Repair it before exporting.");
        if (activeModel != null) document.Adjustments = activeModel.Clone();
        if (discardBrushCorrections)
            XmpBrushCorrections.RemovePassthroughContainers(document);
        else if (restoreBrushCorrections is { } restore)
            XmpBrushCorrections.RestorePassthroughContainers(document, restore);
        return XmpWriter.Serialize(document);
    }
}
