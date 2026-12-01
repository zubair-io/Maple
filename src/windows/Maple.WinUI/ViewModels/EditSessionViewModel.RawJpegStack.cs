// EditSessionViewModel.RawJpegStack.cs — one tile for a same-stem RAW+JPEG
// pair in the Browse grid (#5050, #5848). Local folders fold while the
// device-local Settings switch is on.

using System;
using System.Collections.Generic;
using System.Linq;
using Maple.WinUI.Services;

namespace Maple.WinUI.ViewModels
{
    public partial class EditSessionViewModel
    {
        private bool _localFoldsRawJpegStacks = AppSettings.Load().ShowRawJpegStacks;

        private bool FoldsRawJpegStacks => RawJpegStackFold.ShouldFold(
            _selectedLocalFolder != null, _localFoldsRawJpegStacks,
            RawJpegStackFold.IsFormatFilterActive(FormatFilter));

        public void SetLocalRawJpegStacks(bool folds)
        {
            _localFoldsRawJpegStacks = folds;
            RefoldRawJpegStacks();
        }

        private IReadOnlyList<PhotoItem> FoldPhotos() =>
            RawJpegStackFold.Apply(
                AllPhotos, FoldsRawJpegStacks, requireSharedSidecar: _selectedLocalFolder != null,
                inventory: _selectedLocalFolder != null ? _localPairInventory : null,
                folderFoldsCase: _selectedLocalFolder != null ? _localFolderFoldsCase : null);

        private void ApplyStackRelocation(PhotoItem photo, string newPrimaryPath, string? newCompanionPath)
        {
            var companion = photo.StackCompanion;
            ApplyRenameOutcome(photo, newPrimaryPath);
            if (companion != null && newCompanionPath != null
                && !string.Equals(companion.FilePath, newCompanionPath, StringComparison.Ordinal))
                ApplyRenameOutcome(companion, newCompanionPath);
            photo.RefreshTileAccessibleName();
        }

        private void RefoldRawJpegStacks()
        {
            var foldedBefore = AllPhotos.Where(photo => photo.StackPrimary != null).ToHashSet();
            FoldPhotos();
            if (!foldedBefore.SetEquals(AllPhotos.Where(photo => photo.StackPrimary != null)))
                ApplyFilters();
        }
    }
}
