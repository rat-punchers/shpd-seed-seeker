// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace SeedSeeker;

internal static partial class EnvironmentsDialog
{
    public static async Task ShowAsync(Window owner, ClusterController controller)
    {
        controller.Poll();
        using var helper = new ClusterHelper();
        var role = new RadioButtons
        {
            ItemsSource = new[] { "Control", "Help" }, MaxColumns = 2,
            SelectedIndex = helper.Status.CanJoin ? 0 : 1,
        };
        AutomationProperties.SetName(role, "Role");
        var control = new ControllerPanel(controller);
        var controlSetup = new ControlSetupPanel(controller, () => helper.Status.CanJoin && controller.CanConnect);
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };

        var device = new TextBlock { Style = ResourceStyle("BodyStrongTextBlockStyle"), TextWrapping = TextWrapping.Wrap };
        var state = new TextBlock { TextWrapping = TextWrapping.Wrap };
        AutomationProperties.SetLiveSetting(state, AutomationLiveSetting.Polite);
        var metrics = new Grid { RowSpacing = 10, ColumnSpacing = 12 };
        metrics.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        metrics.ColumnDefinitions.Add(new ColumnDefinition());
        var workers = Metric(metrics, "Active workers");
        var capacity = Metric(metrics, "Worker limit");
        var tested = Metric(metrics, "Seeds tested");
        var matches = Metric(metrics, "Matches sent");
        var rate = Metric(metrics, "Seeds per second");
        var live = new StackPanel { Spacing = 8 };
        live.Children.Add(device);
        live.Children.Add(state);
        live.Children.Add(new Border { Style = ResourceStyle("SettingsCard"), Child = metrics });

        var notice = new InfoBar { IsClosable = false };
        var helpNote = Caption("Keep this panel open to help. Closing it disconnects this PC and stops its work.");
        var dialog = new ContentDialog
        {
            Title = "Environments", XamlRoot = owner.Content.XamlRoot, CloseButtonText = "Close",
        };
        var dismissed = false;
        var windowClosed = false;
        var discoveredOnce = false;
        HelpSetupPanel? helpSetup = null;

        bool Controlling() => role.SelectedIndex != 1;

        void Render(bool stopped = false)
        {
            var status = helper.Status;
            var host = controller.Status;
            var controlling = Controlling();
            role.IsEnabled = status.CanJoin && !host.Active;
            var showControl = controlling && host.Active;
            if (!showControl) control.ClosePopups();
            controlSetup.Root.Visibility = Shown(controlling && role.IsEnabled);
            control.Root.Visibility = Shown(showControl);
            if (helpSetup is not null) helpSetup.Root.Visibility = Shown(!controlling && status.CanJoin);
            live.Visibility = Shown(!controlling && !status.CanJoin);
            helpNote.Visibility = Shown(!controlling);
            dialog.CloseButtonText = showControl ? "Back to search" : "Close";
            if (controlling)
            {
                notice.Severity = InfoBarSeverity.Error;
                notice.Title = host.Description;
                notice.Message = host.Error ?? "Check the host and try again.";
                notice.IsOpen = host.State == "error" || !string.IsNullOrEmpty(host.Error);
                notice.Visibility = Shown(notice.IsOpen);
                dialog.PrimaryButtonText = "";
                dialog.DefaultButton = ContentDialogButton.None;
                controlSetup.Render(status.CanJoin && controller.CanConnect, controller.CanConnect);
                control.Render(host);
                return;
            }

            var failed = status.State == "error" || !string.IsNullOrEmpty(status.Error);
            notice.Severity = failed ? InfoBarSeverity.Error : InfoBarSeverity.Informational;
            notice.Title = status.Description;
            notice.Message = status.Error ?? "Select a nearby controller or enter a host address to join again.";
            notice.IsOpen = failed || (stopped && status.State == "idle");
            notice.Visibility = Shown(notice.IsOpen);
            dialog.PrimaryButtonText = status.CanJoin ? "" : "Stop helping";
            dialog.DefaultButton = ContentDialogButton.None;
            if (status.CanJoin)
            {
                timer.Stop();
                helpSetup?.Render(!host.Active);
                return;
            }

            dialog.IsPrimaryButtonEnabled = true;
            device.Text = status.Name;
            state.Text = status.Description;
            workers.Text = $"{status.Active} of {status.Workers} assigned";
            capacity.Text = status.Capacity.ToString();
            tested.Text = status.Tested.ToString("N0");
            matches.Text = status.Matches.ToString("N0");
            rate.Text = status.Rate.ToString("N1");
            if (!timer.IsEnabled) timer.Start();
        }

        async Task RefreshNearbyAsync()
        {
            if (dismissed || Controlling() || !helper.Status.CanJoin || helper.Discovering) return;
            discoveredOnce = true;
            var task = helper.DiscoverAsync();
            Render();
            try { await task; }
            finally { if (!dismissed) Render(); }
        }

        helpSetup = new HelpSetupPanel(
            helper,
            addressOverride =>
            {
                if (Controlling() || controller.Status.Active || !helper.Status.CanJoin) return;
                helper.Join(addressOverride);
                Render();
            },
            () => _ = RefreshNearbyAsync());

        var panel = new StackPanel { Spacing = 12, Children = { role, notice, controlSetup.Root, helpSetup.Root, live, helpNote, control.Root } };
        dialog.Content = new ScrollViewer
        {
            Content = panel, Width = 432, MaxHeight = 460,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
        };

        role.SelectionChanged += (_, _) =>
        {
            controlSetup.ClearSecrets();
            Render();
            if (!Controlling() && helper.Status.CanJoin && !discoveredOnce) _ = RefreshNearbyAsync();
        };
        dialog.PrimaryButtonClick += (_, args) =>
        {
            args.Cancel = true;
            if (Controlling() || controller.Status.Active || helper.Status.CanJoin) return;
            helper.Stop();
            Render(stopped: true);
        };
        timer.Tick += (_, _) => { helper.Poll(); Render(); };

        void ControllerChanged() => Render();
        controller.Changed += ControllerChanged;

        void Dismiss()
        {
            dismissed = true;
            controller.Changed -= ControllerChanged;
            timer.Stop();
            control.ClosePopups();
            helper.Dispose();
            controlSetup.ClearSecrets();
        }

        void WindowClosed(object sender, WindowEventArgs args) { windowClosed = true; Dismiss(); }
        dialog.Closing += (_, _) => Dismiss();
        owner.Closed += WindowClosed;
        try
        {
            Render();
            if (!Controlling() && helper.Status.CanJoin) _ = RefreshNearbyAsync();
            await dialog.ShowAsync();
        }
        finally
        {
            owner.Closed -= WindowClosed;
            Dismiss();
            if (!windowClosed && controller.Status.State == "error") controller.Disconnect();
        }
    }

    private static Visibility Shown(bool visible) => visible ? Visibility.Visible : Visibility.Collapsed;

    private static Style ResourceStyle(string key) => (Style)Application.Current.Resources[key];

    private static TextBlock Caption(string text) => new() { Text = text, Style = ResourceStyle("Caption") };

    private static TextBlock Metric(Grid grid, string label)
    {
        var row = grid.RowDefinitions.Count;
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        var key = Caption(label);
        key.VerticalAlignment = VerticalAlignment.Center;
        var value = new TextBlock { FontFamily = Palette.Mono, TextAlignment = TextAlignment.Right, TextWrapping = TextWrapping.Wrap };
        Grid.SetRow(key, row);
        Grid.SetRow(value, row);
        Grid.SetColumn(value, 1);
        grid.Children.Add(key);
        grid.Children.Add(value);
        return value;
    }
}
