// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private readonly ClusterController controller = new();
    private readonly DialogGate dialogs = new();
    private bool windowClosed;

    private void InitializeEnvironments()
    {
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        void Tick(object? sender, object e)
        {
            if (windowClosed) { timer.Stop(); return; }
            controller.Poll();
        }
        void Changed()
        {
            if (windowClosed) { timer.Stop(); return; }
            var status = controller.Status;
            if (controller.Find is { Cancelled: true }) StartButton.IsEnabled = false;
            else UpdateStartButtonState();
            if (!status.Active) timer.Stop();
            else if (!timer.IsEnabled) timer.Start();

            ControllerButton.Visibility = status.State == "idle" ? Visibility.Collapsed : Visibility.Visible;
            ControllerButton.Content = status.FinderLabel;
            AutomationProperties.SetName(ControllerButton, $"{status.FinderLabel}. Open Environments");
        }
        timer.Tick += Tick;
        controller.Changed += Changed;
        Closed += (_, _) =>
        {
            windowClosed = true;
            dialogs.Close();
            controller.Changed -= Changed;
            timer.Tick -= Tick;
            timer.Stop();
            gpu.Changed -= RenderGpu;
            controller.Find?.Cancel();
            ClusterCommand.Shutdown();
        };
    }

    private Task<ContentDialogResult?> TryShowDialogAsync(ContentDialog dialog) =>
        dialogs.TryRunAsync(async () => await dialog.ShowAsync());

    private async void Environments_Click(object sender, RoutedEventArgs e)
    {
        ClearCommunityShareLink();
        await dialogs.TryRunAsync(() => EnvironmentsDialog.ShowAsync(
            this, controller, communityHelper ??= new ClusterHelper(), communityGuild));
        RefreshCommunityAfterEnvironments();
    }
}
