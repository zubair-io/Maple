// MainWindow.Reveal.cs — "Show in Explorer" (#2658, mirrors the Apple
// sibling's "Reveal in Finder"): the grid selection's right-click item and
// the sources-tree FOLDERS flyout's item. Both call the same
// `RevealInExplorer` helper; the argument logic lives in
// Services/FileOperations/RevealInFileManagerLogic.cs, WinUI-free and
// unit-tested there (RevealInFileManagerLogicTests). This file is UI-thread
// mechanics only, the same split every other file-operations feature in
// this app uses (MainWindow.Trash.cs, MainWindow.FolderContextMenu.cs).
//
// `explorer.exe /select,"<path>"` goes through `Process.Start` +
// `ProcessStartInfo { UseShellExecute = true }` — no P/Invoke needed.

using System.Diagnostics;
using System.Linq;
using Microsoft.UI.Xaml;
using Maple.WinUI.Services.FileOperations;

namespace Maple.WinUI
{
    public sealed partial class MainWindow
    {
        // --- Grid selection ---

        /// <summary>Gates the grid's "Show in Explorer" item — HIDDEN, not
        /// disabled, when nothing is selected.</summary>
        private void OnPhotoGridContextFlyoutOpening(object? sender, object e)
        {
            var visible = ViewModel.SelectedPhotos.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
            RevealInExplorerMenuItem.Visibility = visible;
            RevealInExplorerSeparator.Visibility = visible;
        }

        /// <summary>Reveals the first photo in the active grid selection —
        /// see RevealInFileManagerLogic's file header for why "first"
        /// rather than one Explorer window per selected photo.</summary>
        private void OnRevealSelectedPhotosInExplorer(object sender, RoutedEventArgs e)
        {
            if (ViewModel.SelectedPhotos.FirstOrDefault() is { } photo)
                RevealInExplorer(photo.FilePath);
        }

        // --- Sources-tree FOLDERS flyout ---

        /// <summary>Every FOLDERS-tree row is a local (or SMB/UNC) path by
        /// construction (see EditSessionViewModel.FolderCrud.cs's header),
        /// so this item needs no eligibility gate — only
        /// the same "still-loading placeholder row" guard every other
        /// action in this flyout already applies via
        /// ResolveFolderContextTargetAsync.</summary>
        private async void OnRevealFolderInExplorer(object sender, RoutedEventArgs e)
        {
            if (await ResolveFolderContextTargetAsync(sender) is not { } node)
                return;
            RevealInExplorer(node.Path);
        }

        // --- Shared ---

        private static void RevealInExplorer(string path)
        {
            Process.Start(new ProcessStartInfo(
                "explorer.exe", RevealInFileManagerLogic.SelectArgument(path))
            {
                UseShellExecute = true,
            });
        }
    }
}
