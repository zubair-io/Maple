using System;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Maple.UI.Atoms;
using Maple.WinUI.Services.Transfer;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Maple.WinUI;

public sealed partial class MainWindow
{
    private async void OnTransferRecovery(object sender, RoutedEventArgs e) => await RunModalFlowGuardedAsync(async () =>
    {
        var rows = new StackPanel { Spacing = 12 };
        var host = new ContentDialog { Title = "Transfer recovery", XamlRoot = Content.XamlRoot,
            Content = new ScrollViewer { Content = rows, MaxHeight = 440 }, CloseButtonText = "Close" };
        Func<Task>? selected = null;
        void Add(string label, Func<Task> open)
        {
            var button = new MuiButton { Label = label, HorizontalAlignment = HorizontalAlignment.Stretch };
            button.Click += (_, _) => { selected = open; host.Hide(); };
            rows.Children.Add(button);
        }
        try
        {
            if (Directory.Exists(LocalTransferRoot))
                foreach (var directory in Directory.EnumerateDirectories(LocalTransferRoot).OrderDescending())
                {
                    if (!File.Exists(Path.Combine(directory, "job.json"))) continue;
                    var id = Path.GetFileName(directory);
                    try
                    {
                        var job = await LocalTransferJob.OpenAsync(LocalTransferRoot, id);
                        var summary = await job.SummaryAsync();
                        Add($"{File.GetLastWriteTime(Path.Combine(directory, "job.json")):g} • {summary.Applied} applied, {summary.Pending} pending, {summary.Failures.Count} failed",
                            () => ShowTransferJobAsync(job, false));
                    }
                    catch (Exception error)
                    {
                        rows.Children.Add(new TextBlock { Text = $"Could not read job {id}: {error.Message}", TextWrapping = TextWrapping.Wrap });
                    }
                }
            if (rows.Children.Count == 0) rows.Children.Add(new TextBlock { Text = "No saved transfer jobs." });
            await host.ShowAsync();
            if (selected != null) await selected();
        }
        catch (Exception error) { await ShowMessageAsync("Transfer recovery", error.Message); }
    });

    private async Task ShowTransferJobAsync(LocalTransferJob job, bool start, Models.AdjustmentState? undoBefore = null)
    {
        var status = new TextBlock { TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        var failures = new TextBlock { TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };
        var progress = new MuiProgress { Label = "Transfer progress" };
        var resume = new MuiButton { Label = "Resume pending" };
        var retry = new MuiButton { Label = "Retry failed only" };
        var reconnect = new MuiButton { Label = "Refresh status" };
        var panel = new StackPanel { Spacing = 12 };
        panel.Children.Add(status); panel.Children.Add(progress);
        panel.Children.Add(new ScrollViewer { Content = failures, MaxHeight = 220 });
        panel.Children.Add(resume); panel.Children.Add(retry); panel.Children.Add(reconnect);
        var host = new ContentDialog { Title = "Transfer settings", Content = panel, XamlRoot = Content.XamlRoot, CloseButtonText = "Close" };
        CancellationTokenSource? operation = null;
        bool busy = false;
        bool canResume = false, canRetry = false;
        var selectedPhoto = ViewModel.SelectedPhoto;
        void Status(string text) { status.Text = text; AnnounceRename(text); }
        void Enable()
        {
            resume.IsEnabled = !busy && canResume;
            retry.IsEnabled = !busy && canRetry;
            reconnect.IsEnabled = !busy;
            host.CloseButtonText = busy ? "Cancel after current photo" : "Close";
        }
        void LocalSummary(TransferJobSummary summary)
        {
            canResume = summary.Pending > 0; canRetry = summary.Failures.Count > 0;
            Status($"{summary.Applied} applied, {summary.Pending} pending, {summary.Failures.Count} failed." + (summary.Cancelled ? " Cancelled after the in-flight write." : ""));
            failures.Text = string.Join("\n", summary.Failures.Select(f => f.Name + ": " + f.Reason));
            progress.Value = 100.0 * (summary.Applied + summary.Failures.Count) / job.Count;
        }
        async Task RunAsync(string action)
        {
            if (busy) return;
            busy = true; operation?.Dispose(); operation = new(); Enable();
            try
            {
                await ViewModel.PrepareMetadataAsync();
                if (action == "refresh") LocalSummary(await job.SummaryAsync());
                else LocalSummary(await job.RunAsync(action == "retry", operation.Token,
                    new TransferProgress(p => { progress.Value = 100.0 * (p.Applied + p.Failed) / p.Total; Status($"{p.Applied} applied, {p.Failed} failed, {p.Pending} pending. {p.Current}"); })));
                if (undoBefore != null && (selectedPhoto == null || !await job.IsCurrentAppliedAsync(selectedPhoto.FilePath))) undoBefore = null;
                if (selectedPhoto != null)
                {
                    await ViewModel.RefreshAfterTransferAsync(selectedPhoto, undoBefore);
                    undoBefore = null;
                }
                await ViewModel.RefreshLocalTransferThumbnailsAsync(job);
            }
            catch (Exception error)
            {
                Status(error.Message + "\nThe saved job is retained. Refresh status or reopen Edit → Transfer recovery before trying again.");
            }
            finally { busy = false; Enable(); }
        }
        resume.Click += async (_, _) => await RunAsync("resume");
        retry.Click += async (_, _) => await RunAsync("retry");
        reconnect.Click += async (_, _) => await RunAsync("refresh");
        host.Opened += async (_, _) => await RunAsync(start ? "start" : "refresh");
        host.Closing += (_, args) =>
        {
            if (busy) { args.Cancel = true; operation?.Cancel(); Status("Cancelling after the current operation…"); }
        };
        try { await host.ShowAsync(); }
        finally { operation?.Dispose(); }
    }

    private sealed class TransferProgress(Action<TransferJobProgress> report) : IProgress<TransferJobProgress>
    {
        public void Report(TransferJobProgress progress) => report(progress);
    }
}
