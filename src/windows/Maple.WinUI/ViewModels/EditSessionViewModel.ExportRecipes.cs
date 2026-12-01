using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Maple.WinUI.Services.Export;
using Maple.WinUI.Services.Xmp;

namespace Maple.WinUI.ViewModels;

public partial class EditSessionViewModel
{
    /// <summary>Capture the active model on the UI thread before any background work.</summary>
    public Task<IReadOnlyList<ExportInput>> CaptureExportInputsAsync(CancellationToken cancellation = default)
    {
        var selected = SelectedPhotos.Count > 0 ? SelectedPhotos.ToArray()
            : SelectedPhoto is { } photo ? new[] { photo } : Array.Empty<PhotoItem>();
        var open = _openPhoto;
        var adjustments = Adjustments.Clone();
        var inputs = selected.Select(p =>
        {
            var isOpen = ReferenceEquals(p, open);
            var pending = _localMetadataWrites.ReadPendingSnapshot(p.FilePath);
            return new
            {
                p.FilePath,
                Stem = Path.GetFileNameWithoutExtension(p.FileName),
                Captured = p.CaptureDate?.ToString("yyyy:MM:dd HH:mm:ss", CultureInfo.InvariantCulture),
                IsOpen = isOpen,
                Pending = pending,
                DiscardBrushCorrections = isOpen
                    ? ShouldDiscardBrushCorrectionsFor(p.FilePath)
                    : pending?.DiscardBrushCorrections ?? false,
                RestoreBrushCorrections = isOpen
                    ? BrushCorrectionsToRestoreFor(p.FilePath, adjustments)
                    : pending?.RestoreBrushCorrections,
            };
        }).ToArray();
        return Task.Run<IReadOnlyList<ExportInput>>(async () =>
        {
            var snapshots = new List<ExportInput>();
            foreach (var p in inputs)
            {
                cancellation.ThrowIfCancellationRequested();
                try
                {
                    var sidecar = SidecarStore.SidecarPathFor(p.FilePath);
                    var xml = File.Exists(sidecar) ? await File.ReadAllTextAsync(sidecar, cancellation) : null;
                    snapshots.Add(new ExportInput(p.FilePath, ExportSnapshot.Serialize(xml,
                        p.IsOpen ? adjustments : p.Pending?.Document.Adjustments,
                        p.DiscardBrushCorrections,
                        p.RestoreBrushCorrections), p.Stem, p.Captured));
                }
                catch (Exception error) when (error is not OperationCanceledException and not OutOfMemoryException)
                { throw new IOException($"Cannot queue {p.Stem}: {error.Message}", error); }
            }
            return snapshots;
        }, cancellation);
    }

    public string[] ExportProtectedOriginals() => AllPhotos.Select(p => p.FilePath).ToArray();
}
