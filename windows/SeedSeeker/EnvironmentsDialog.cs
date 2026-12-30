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
        var link = new PasswordBox
        {
            Header = "Private helper URL",
            PlaceholderText = "Paste the one-time link",
            PasswordRevealMode = PasswordRevealMode.Hidden,
        };
        var destination = Caption("");
        var name = new TextBox { Header = "Device name", MaxLength = ClusterHelper.NameLimit, Text = "Windows PC" };
        var limit = new ComboBox
        {
            Header = "CPU limit", HorizontalAlignment = HorizontalAlignment.Stretch,
            ItemsSource = Enumerable.Range(1, helper.WorkerLimit).Select(n => n == 1 ? "1 worker" : $"{n} workers").ToArray(),
            SelectedIndex = 0,
        };
        var options = new Grid { ColumnSpacing = 12 };
        options.ColumnDefinitions.Add(new ColumnDefinition());
        options.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Grid.SetColumn(limit, 1);
        options.Children.Add(name);
        options.Children.Add(limit);

        var instructions = new TextBlock
        {
            Text = "On the controlling device, choose Environments → Pair device. Paste the original link below before opening it.",
            TextWrapping = TextWrapping.Wrap,
        };
        var warning = Caption("Only join a host you trust on a private network. It can use this PC’s CPU up to your limit and receive matches. HTTP is unencrypted.");
        var helpSetup = new StackPanel { Spacing = 12, Children = { instructions, link, destination, options, warning } };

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
        var panel = new StackPanel { Spacing = 12, Children = { role, notice, controlSetup.Root, helpSetup, live, helpNote, control.Root } };
        var dialog = new ContentDialog
        {
            Title = "Environments", XamlRoot = owner.Content.XamlRoot, CloseButtonText = "Close",
            Content = new ScrollViewer
            {
                Content = panel, Width = 432, MaxHeight = 460,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
            },
        };

        bool Controlling() => role.SelectedIndex != 1;
        void ValidateHelp()
        {
            if (Controlling() || !helper.Status.CanJoin) return;
            var text = link.Password.Trim();
            var host = ClusterHelper.Destination(text);
            destination.Text = host is not null ? $"Connect to {host}" : "Paste the full link from Pair device.";
            destination.Visibility = Shown(text.Length != 0);
            dialog.IsPrimaryButtonEnabled = host is not null && ClusterHelper.ValidName(name.Text);
        }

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
            helpSetup.Visibility = Shown(!controlling && status.CanJoin);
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
            notice.Message = status.Error ?? "Use a new pairing link to join again.";
            notice.IsOpen = failed || (stopped && status.State == "idle");
            notice.Visibility = Shown(notice.IsOpen);
            dialog.PrimaryButtonText = status.CanJoin ? "Join as helper" : "Stop helping";
            dialog.DefaultButton = status.CanJoin ? ContentDialogButton.Primary : ContentDialogButton.None;
            if (status.CanJoin)
            {
                timer.Stop();
                ValidateHelp();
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

        role.SelectionChanged += (_, _) => { link.Password = ""; controlSetup.ClearSecrets(); Render(); };
        link.PasswordChanged += (_, _) => ValidateHelp();
        name.TextChanged += (_, _) => ValidateHelp();
        dialog.PrimaryButtonClick += (_, args) =>
        {
            args.Cancel = true;
            if (Controlling() || controller.Status.Active) return;
            var joining = helper.Status.CanJoin;
            if (joining)
            {
                helper.Join(link.Password, name.Text, limit.SelectedIndex + 1);
                link.Password = "";
            }
            else helper.Stop();
            Render(stopped: !joining);
        };
        timer.Tick += (_, _) => { helper.Poll(); Render(); };

        void ControllerChanged() => Render();
        controller.Changed += ControllerChanged;

        var closed = false;
        void Dismiss()
        {
            controller.Changed -= ControllerChanged;
            timer.Stop();
            control.ClosePopups();
            helper.Dispose();
            link.Password = "";
            controlSetup.ClearSecrets();
        }

        void WindowClosed(object sender, WindowEventArgs args) { closed = true; Dismiss(); }
        dialog.Closing += (_, _) => Dismiss();
        owner.Closed += WindowClosed;
        try
        {
            Render();
            await dialog.ShowAsync();
        }
        finally
        {
            owner.Closed -= WindowClosed;
            Dismiss();
            if (!closed && controller.Status.State == "error") controller.Disconnect();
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
