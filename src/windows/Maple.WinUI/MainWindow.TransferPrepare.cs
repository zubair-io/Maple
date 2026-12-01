using System;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Maple.UI.Atoms;
using Maple.WinUI.Services.Transfer;
using Microsoft.UI.Xaml.Controls;

namespace Maple.WinUI;

public sealed partial class MainWindow
{
    private async Task<LocalTransferJob?> PrepareTransferJobAsync(TransferPhoto[] targets, PreparedTransfer prepared)
    {
        using var cancellation = new CancellationTokenSource();
        var panel = new StackPanel { Spacing = 12 };
        panel.Children.Add(new TextBlock { Text = "Saving the recovery plan before changing any photos.", TextWrapping = Microsoft.UI.Xaml.TextWrapping.Wrap });
        panel.Children.Add(new MuiProgress { IsIndeterminate = true, Label = "Preparing transfer" });
        var host = new ContentDialog { Title = "Preparing transfer", Content = panel, XamlRoot = Content.XamlRoot, CloseButtonText = "Cancel" };
        LocalTransferJob? job = null;
        Exception? failure = null;
        bool busy = true;
        host.Closing += (_, args) =>
        {
            if (busy) { args.Cancel = true; cancellation.Cancel(); }
        };
        host.Opened += async (_, _) =>
        {
            try
            {
                // Publish the ledger before the first photo write, so recovery
                // can find it if cancellation or exit interrupts the transfer.
                var inputs = targets.Select(t => new TransferJobInput(t.Path, t.Name,
                    prepared.Snapshots[t.Path].ExpectedHash!, prepared.Preview.Patches[t.Path])).ToArray();
                job = await LocalTransferJob.CreateAsync(LocalTransferRoot, inputs, cancellation.Token);
            }
            catch (OperationCanceledException) when (cancellation.IsCancellationRequested) { }
            catch (Exception error) { failure = error; }
            finally { busy = false; host.Hide(); }
        };
        await host.ShowAsync();
        if (failure != null) throw failure;
        if (cancellation.IsCancellationRequested)
        {
            await ShowMessageAsync("Transfer cancelled", "No photo writes started. Any completed recovery plan is available in Edit → Transfer recovery.");
            return null;
        }
        return job;
    }
}
