// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private readonly ClusterController controller = new();

    private void InitializeEnvironments()
    {
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        timer.Tick += (_, _) => controller.Poll();
        controller.Changed += () =>
        {
            var status = controller.Status;
            if (controller.Find is { Cancelled: true }) StartButton.IsEnabled = false;
            if (!status.Active) timer.Stop();
            else if (!timer.IsEnabled) timer.Start();

            ControllerButton.Visibility = status.State == "idle" ? Visibility.Collapsed : Visibility.Visible;
            ControllerButton.Content = status.FinderLabel;
            AutomationProperties.SetName(ControllerButton, $"{status.FinderLabel}. Open Environments");
        };
        Closed += (_, _) =>
        {
            timer.Stop();
            controller.Find?.Cancel();
            controller.Find?.Session?.Dispose();
            ClusterCommand.Shutdown();
        };
    }

    private async void Environments_Click(object sender, RoutedEventArgs e) =>
        await EnvironmentsDialog.ShowAsync(this, controller);
}
