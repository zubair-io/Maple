using System;
using System.Threading;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Maple.WinUI.Services;

namespace Maple.WinUI
{
    /// <summary>Folder picker, export dialogs, and the Settings window.</summary>
    public sealed partial class MainWindow
    {
        private SettingsWindow? _settingsWindow;

        /// <summary>File → Settings… (MN3, #3052). One window at a time —
        /// reopening just activates the existing one. The sidebar preference
        /// already has an owner here, so it is handed over as a callback and
        /// Settings never duplicates its state handling.</summary>
        private void OnOpenSettings(object sender, RoutedEventArgs e)
        {
            if (_settingsWindow == null)
            {
                var window = new SettingsWindow(
                    ViewModel,
                    setSidebarVisible: visible => SetSidebarHidden(!visible));
                window.Closed += (_, _) => _settingsWindow = null;
                _settingsWindow = window;
            }
            _settingsWindow.Activate();
        }

        private async void OnOpenDirectory(object sender, RoutedEventArgs e)
        {
            try
            {
                var folder = DesktopFolderPicker.Pick(WinRT.Interop.WindowNative.GetWindowHandle(this));
                if (folder != null)
                {
                    ViewModel.AddLibraryFolder(folder);
                    SetMode(ShellMode.Browse);
                }
            }
            catch (System.Runtime.InteropServices.COMException error)
            {
                DiagLog.Write($"[folder-picker] {error}");
                await ShowMessageAsync("Folder picker failed", "Windows could not open the selected folder. Try again, or open a photo from File Explorer.");
            }
        }

        /// <summary>Drill into a subfolder from its grid tile — the inline
        /// counterpart of the sidebar tree (docs/spec/13-windows-shell.md).</summary>
        private void OnBrowseFolderTileClick(object sender, ItemClickEventArgs e)
        {
            if (e.ClickedItem is ViewModels.FolderNode { IsPlaceholder: false, IsUnavailable: false } local)
                ViewModel.LoadDirectory(local.Path);
        }

        // One-dialog-at-a-time protection (#2754) for this generic
        // informational/error dialog specifically — the shared entry point
        // Export, Remove Folder, and now
        // MainWindow.DropMount.cs's unsupported-drop explanation all funnel
        // through. A real SemaphoreSlim queue, not a SingleFlightGate:
        // unlike the per-FLOW gates (MainWindow.Trash.cs's _deleteGate and
        // friends), which reject a re-entrant call outright because it's
        // the SAME operation firing twice, two callers here are usually two
        // DIFFERENT, both-legitimate messages — dropping the second
        // silently would hide it from the user, so it waits its turn
        // instead. This does not (and can't, without a much bigger
        // refactor) protect the handful of flows that build their own
        // ad hoc ContentDialog directly (RunDragMoveAsync's progress
        // dialog, RunDeleteSelectedPhotosAsync's confirm/progress dialogs,
        // etc.) — each of those already carries its own SingleFlightGate
        // against re-entering itself, which is the collision that's
        // actually reachable in practice for those flows.
        private readonly SemaphoreSlim _messageDialogGate = new(1, 1);

        private async System.Threading.Tasks.Task ShowMessageAsync(string title, string message)
        {
            await _messageDialogGate.WaitAsync();
            try
            {
                // The window can close while this call was queued behind
                // another dialog (#2754) — XamlRoot goes null once Content
                // is torn down, and ContentDialog.ShowAsync() throws given
                // a null XamlRoot rather than just no-opping. Bail quietly:
                // there's no window left to show a message in.
                var xamlRoot = (this.Content as FrameworkElement)?.XamlRoot;
                if (xamlRoot == null)
                {
                    DiagLog.Write($"[dialog] skipped \"{title}\" — window has no XamlRoot");
                    return;
                }
                var dialog = new ContentDialog
                {
                    Title = title,
                    Content = new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap },
                    CloseButtonText = "OK",
                    XamlRoot = xamlRoot,
                };
                await dialog.ShowAsync();
            }
            finally
            {
                _messageDialogGate.Release();
            }
        }
    }
}
