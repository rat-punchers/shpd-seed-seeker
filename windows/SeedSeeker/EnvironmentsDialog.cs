// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace SeedSeeker;

internal static partial class EnvironmentsDialog
{
    public static async Task ShowAsync(Window owner, ClusterController controller, ClusterHelper helper,
        GuildVolunteer? guild = null)
    {
        bool Volunteering() => guild?.Status.IsActive == true;
        bool CanStart() => !Volunteering() && helper.Status.CanJoin && controller.CanConnect;

        controller.Poll();
        helper.Poll();
        guild?.Poll();
        var initial = NetworkPresentation.InitialRole(controller.Status, helper.Status);
        var role = RoleSelector(initial);
        var control = new ControllerPanel(controller);
        var controlSetup = new ControlSetupPanel(controller, CanStart);
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };

        var device = new TextBlock { Style = ResourceStyle("BodyStrongTextBlockStyle"), TextWrapping = TextWrapping.Wrap };
        var state = new TextBlock { TextWrapping = TextWrapping.Wrap };
        AutomationProperties.SetLiveSetting(state, AutomationLiveSetting.Polite);
        var metrics = Totals(out var rate, out var tested, out var matches);
        var workers = Heading("");
        var busy = new ProgressBar { Minimum = 0 };
        AutomationProperties.SetName(busy, "Active CPU workers");
        var live = new StackPanel { Spacing = 12, Children = {
            Row(device, state), metrics, workers, busy,
        } };

        var notice = new InfoBar { IsClosable = false };
        var helpNote = Caption("Helping continues until you stop or quit Seed Seeker.");
        var dialog = new ContentDialog
        {
            Title = "Environments", XamlRoot = owner.Content.XamlRoot, CloseButtonText = "Close",
        };
        var scroll = new ScrollViewer
        {
            Width = 440,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
        };

        var dismissed = false;
        var windowClosed = false;
        var discoveredOnce = false;
        HelpSetupPanel? helpSetup = null;

        NetworkRole Selection() => role.SelectedItem?.Tag is NetworkRole value ? value : initial;
        bool Controlling() => Selection() != NetworkRole.Help;

        void Render(bool stopped = false)
        {
            var status = helper.Status;
            var host = controller.Status;
            var controlling = Controlling();
            var volunteering = Volunteering();
            role.IsEnabled = !volunteering && status.CanJoin && !host.Active;
            role.Visibility = Shown(role.IsEnabled);
            var showControl = !volunteering && controlling && host.Active;
            scroll.MaxHeight = Math.Clamp(dialog.XamlRoot.Size.Height - (role.IsEnabled ? 290 : 235), 220, 520);
            if (!showControl) control.ClosePopups();
            controlSetup.Root.Visibility = Shown(controlling && role.IsEnabled);
            control.Root.Visibility = Shown(showControl);
            if (helpSetup is not null) helpSetup.Root.Visibility = Shown(!controlling && role.IsEnabled);
            live.Visibility = Shown(!volunteering && !controlling && !status.CanJoin);
            helpNote.Visibility = live.Visibility;
            dialog.CloseButtonText = showControl ? "Back to search" : "Close";
            dialog.DefaultButton = ContentDialogButton.None;
            dialog.PrimaryButtonText = live.Visibility == Visibility.Visible ? "Stop helping" : "";
            dialog.IsPrimaryButtonEnabled = !volunteering;
            if (volunteering || live.Visibility == Visibility.Visible)
            {
                if (!timer.IsEnabled) timer.Start();
            }
            else timer.Stop();

            if (controlling || volunteering) controlSetup.Render(Selection(), volunteering);
            if ((!controlling && status.CanJoin) || volunteering) helpSetup?.Render(controller.CanConnect, volunteering);
            if (volunteering)
            {
                notice.Severity = InfoBarSeverity.Informational;
                notice.Title = "Seed Guild";
                notice.Message = "Stop volunteering for Seed Guild before hosting or joining a cluster.";
                notice.IsOpen = true;
                notice.Visibility = Visibility.Visible;
                return;
            }
            if (controlling)
            {
                notice.Severity = InfoBarSeverity.Error;
                notice.Title = host.Description;
                notice.Message = host.Error ?? "Check the host and try again.";
                notice.IsOpen = host.State == "error" || !string.IsNullOrEmpty(host.Error);
                notice.Visibility = Shown(notice.IsOpen);
                control.Render(host);
                return;
            }

            var failed = status.State == "error" || !string.IsNullOrEmpty(status.Error);
            notice.Severity = failed ? InfoBarSeverity.Error : InfoBarSeverity.Informational;
            notice.Title = status.Description;
            notice.Message = status.Error ?? "Select a nearby controller or enter a host address to join again.";
            notice.IsOpen = failed || (stopped && status.State == "idle");
            notice.Visibility = Shown(notice.IsOpen);
            if (status.CanJoin) return;

            device.Text = status.Name;
            state.Text = status.Description;
            workers.Text = $"{status.Active} active · {status.Workers} assigned · limit {status.Capacity}";
            busy.Maximum = Math.Max(1, status.Capacity);
            busy.Value = Math.Clamp(status.Active, 0, Math.Max(1, status.Capacity));
            tested.Text = status.Tested.ToString("N0");
            matches.Text = status.Matches.ToString("N0");
            rate.Text = status.Rate.ToString("N1");
        }

        async Task RefreshNearbyAsync()
        {
            if (dismissed || Volunteering() || Controlling() || !helper.Status.CanJoin || helper.Discovering) return;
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
                if (Controlling() || !CanStart()) return;
                helper.Join(addressOverride);
                Render();
            },
            () => _ = RefreshNearbyAsync());

        var panel = new StackPanel { Spacing = 12, Children = { notice, controlSetup.Root, helpSetup.Root, live, helpNote, control.Root } };
        scroll.Content = panel;

        dialog.Content = new StackPanel { Spacing = 12, Children = { role, scroll } };
        role.SelectionChanged += (_, _) =>
        {
            scroll.ChangeView(null, 0, null, true);
            controlSetup.ClearSecrets();
            Render();
            if (!Controlling() && helper.Status.CanJoin && !discoveredOnce) _ = RefreshNearbyAsync();
        };
        dialog.PrimaryButtonClick += (_, args) =>
        {
            args.Cancel = true;
            if (Volunteering() || Controlling() || controller.Status.Active || helper.Status.CanJoin) return;
            helper.Stop();
            Render(stopped: true);
        };
        timer.Tick += (_, _) => { helper.Poll(); guild?.Poll(); Render(); };

        void ControllerChanged() => Render();
        controller.Changed += ControllerChanged;

        void Dismiss()
        {
            dismissed = true;
            controller.Changed -= ControllerChanged;
            timer.Stop();
            control.ClosePopups();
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
}
