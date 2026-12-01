using System;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Maple.WinUI.Services;
using Maple.WinUI.Services.Transfer;
using Maple.WinUI.Services.Xmp;

namespace Maple.WinUI.ViewModels;

public partial class EditSessionViewModel
{
    public async Task RefreshLocalTransferThumbnailsAsync(Services.Transfer.LocalTransferJob job)
    {
        var visible = AllPhotos.Where(photo => !string.IsNullOrWhiteSpace(photo.FilePath))
            .ToLookup(photo => Path.GetFullPath(photo.FilePath), StringComparer.OrdinalIgnoreCase);
        await foreach (var path in job.CurrentAppliedPathsAsync())
        {
            if (_disposed) return;
            foreach (var photo in visible[path])
            {
                if (!AllPhotos.Contains(photo) || ReferenceEquals(photo, SelectedPhoto)) continue;
                await RefreshLocalThumbnailAsync(photo, CancellationToken.None);
            }
        }
    }

    /// <summary>Reload acknowledged sidecars after external batch delivery. The
    /// batch journal owns recovery. A transfer initiated in this window retains
    /// one undo boundary even when the sidecar watcher wins the reload race.</summary>
    public async Task RefreshAfterTransferAsync(PhotoItem photo, Models.AdjustmentState? undoBefore = null)
    {
        var version = _photoOpenVersion;
        var snapshot = await TransferSnapshot.ReadAsync(photo.FilePath, CancellationToken.None);
        await OnUiAcknowledgedAsync(() =>
        {
            if (_disposed || version != _photoOpenVersion || !ReferenceEquals(SelectedPhoto, photo)) return;
            if (_sidecarDirty) throw new InvalidOperationException("Newer edits are pending; reload the photo after saving them.");
            var before = Adjustments;
            var doc = snapshot.Document;
            photo.Rating = doc.Rating ?? 0; photo.FlagStatus = doc.Flag ?? "none"; photo.ColorLabel = doc.ColorLabel;
            var changed = XmpWriter.Fingerprint(before) != XmpWriter.Fingerprint(doc.Adjustments);
            var recordUndo = undoBefore != null && XmpWriter.Fingerprint(undoBefore) !=
                XmpWriter.Fingerprint(doc.Adjustments);
            if (recordUndo)
            {
                _undoTimer?.Dispose(); _undoTimer = null;
                UndoHistoryLogic.Push(_undoStack, _redoStack, undoBefore!.Clone(), UndoDepth);
                _undoBaseline = doc.Adjustments.Clone();
            }
            if (!changed)
            {
                return;
            }
            _undoTimer?.Dispose(); _undoTimer = null;
            ReleaseBrushRasters();
            Adjustments = doc.Adjustments;
            if (!recordUndo) { _undoStack.Clear(); _redoStack.Clear(); }
            _undoBaseline = Adjustments.Clone();
            SyncSlidersFromModel();
            RefreshRenderAfterModelChange(before);
            RefreshLocalPreview();
        });
    }
}
