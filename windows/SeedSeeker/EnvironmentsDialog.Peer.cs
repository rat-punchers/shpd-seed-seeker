// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace SeedSeeker;

internal static partial class EnvironmentsDialog
{
    private sealed class PeerCard
    {
        public Border Root { get; }
        private readonly TextBlock name = Heading("");
        private readonly TextBlock details = Caption("");
        private readonly TextBlock stats = Caption("");
        private readonly ProgressBar load = new() { Minimum = 0 };
        private readonly TextBlock error = Caption("");
        private readonly Button edit = new() { Content = "Edit" };
        private readonly Button forget;
        private readonly HashSet<Flyout> openFlyouts = [];
        private readonly ClusterController controller;
        private ClusterPeer peer;

        public PeerCard(ClusterController controller, ClusterPeer peer)
        {
            this.controller = controller;
            this.peer = peer;
            var editor = Editor();
            TrackFlyout(openFlyouts, editor);
            edit.Flyout = editor;
            forget = Confirm("Forget", "Remove this helper? It can join again from the Help tab.", () => controller.Forget(peer.Id), out var forgetFlyout);
            TrackFlyout(openFlyouts, forgetFlyout);
            var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, Children = { edit, forget } };
            error.Foreground = Palette.Danger;
            Root = Card(new StackPanel { Spacing = 6, Children = { Row(name, actions), details, load, stats, error } });
        }

        public void ClosePopups() => HideTrackedFlyouts(openFlyouts);

        public void Render(ClusterPeer current, bool connected)
        {
            peer = current;
            if (!connected) ClosePopups();
            name.Text = peer.Name;
            var connection = peer.Online ? "Online" : "Offline";
            var enabled = peer.Enabled ? "Enabled" : "Disabled";
            details.Text = $"{connection} · {peer.Kind} · {enabled} · {peer.Active} of {peer.Workers} workers active";
            load.Maximum = Math.Max(1, peer.Capacity);
            load.Value = Math.Clamp(peer.Active, 0, Math.Max(1, peer.Capacity));
            AutomationProperties.SetName(load, $"Active workers on {peer.Name}");
            stats.Text = Stats(peer.Rate, peer.Tested, peer.Matches);
            error.Text = peer.Error ?? "";
            error.Visibility = Shown(!string.IsNullOrEmpty(peer.Error));
            edit.IsEnabled = forget.IsEnabled = connected;
            AutomationProperties.SetName(edit, $"Edit {peer.Name}");
            AutomationProperties.SetName(forget, $"Forget {peer.Name}");
        }

        private Flyout Editor()
        {
            var field = new TextBox { Header = "Device name", MaxLength = ClusterHelper.NameLimit };
            var workers = new ComboBox { Header = "CPU workers", HorizontalAlignment = HorizontalAlignment.Stretch };
            var enabled = new CheckBox { Content = "Enabled for searches" };
            var detail = Caption("");
            var save = new Button
            {
                Content = "Save", Style = ResourceStyle("AccentButtonStyle"), HorizontalAlignment = HorizontalAlignment.Right,
            };
            var flyout = new Flyout
            {
                Content = new StackPanel { Width = 256, Spacing = 12, Children = { field, workers, detail, enabled, save } },
            };
            flyout.Opening += (_, _) =>
            {
                field.Text = peer.Name;
                detail.Text = $"This device offers up to {peer.Capacity} workers.";
                workers.ItemsSource = Enumerable.Range(1, peer.Capacity).ToArray();
                workers.SelectedIndex = peer.Workers - 1;
                enabled.IsChecked = peer.Enabled;
            };
            field.TextChanged += (_, _) => save.IsEnabled = ClusterHelper.ValidName(field.Text);
            save.Click += (_, _) =>
            {
                flyout.Hide();
                controller.Configure(peer.Id, field.Text, workers.SelectedIndex + 1, enabled.IsChecked == true);
            };
            return flyout;
        }
    }
}
