using System;
using System.Threading;
using CommunityToolkit.Mvvm.ComponentModel;

namespace Maple.WinUI.ViewModels
{
    public partial class EditSessionViewModel
    {
        [ObservableProperty] private bool _isLibraryLoading;
        [ObservableProperty] private string _libraryLoadStatus = string.Empty;
        private string? _selectedLocalFolder;
        public event Action? BrowseLocationChanged;

        public System.Collections.Generic.IEnumerable<(string Label, Action Navigate)> BrowseAncestors()
        {
            var result = new System.Collections.Generic.List<(string, Action)>();
            if (_selectedLocalFolder is { } local)
            {
                for (var path = local; !string.IsNullOrEmpty(path); path = System.IO.Path.GetDirectoryName(path.TrimEnd(System.IO.Path.DirectorySeparatorChar)))
                {
                    var target = path;
                    result.Insert(0, (path, () => LoadDirectory(target)));
                    if (path == System.IO.Path.GetPathRoot(path)) break;
                }
            }
            return result;
        }

        private void BeginBrowse(string local)
        {
            _selectedLocalFolder = local;
            DateFilterStart = null;
            DateFilterEndExclusive = null;
            IsLibraryLoading = true;
            LibraryLoadStatus = "Loading…";
            SelectedPhoto = null;
            SyncSelectedPhotos(Array.Empty<PhotoItem>());
            AllPhotos.Clear();
            BrowseFolders.Clear();
            ApplyFilters();
            SynchronizeFolderSelection();
            BrowseLocationChanged?.Invoke();
        }

        // Run again when lazy children arrive, so navigation from a tile,
        // picker, drop or a newly restored root reveals the same tree path.
        private void SynchronizeFolderSelection() => FolderNavigation.Synchronize(
            FolderTree, _selectedLocalFolder, LoadFolderChildren);

        private void FinishBrowse(CancellationTokenSource owner, string status)
        {
            if (_libraryCts != owner || owner.IsCancellationRequested) return;
            LibraryLoadStatus = status;
            IsLibraryLoading = false;
        }
    }
}
