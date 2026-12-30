// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace SeedSeeker;

internal static partial class EnvironmentsDialog
{
    private sealed class ControllerPanel
    {
        public StackPanel Root { get; } = new() { Spacing = 12 };
        private readonly TextBlock state = Heading("");
        private readonly TextBlock origin = Caption("");
        private readonly TextBlock total = Caption("");
        private readonly TextBlock hint = Caption("");
        private readonly Border broadcastCard;
        private readonly TextBlock broadcastHeading = Heading("");
        private readonly TextBlock broadcastOrigin = Caption("");
        private readonly TextBlock broadcastNote = Caption("");
        private readonly Button copyAddress = new() { Content = "Copy address", VerticalAlignment = VerticalAlignment.Center };
        private readonly ToggleSwitch local = new() { Style = ResourceStyle("CompactToggle") };
        private readonly TextBlock localStats = Caption("");
        private readonly TextBlock disconnectPrompt = Caption("");
        private readonly Button disconnectConfirm = new() { HorizontalAlignment = HorizontalAlignment.Right };
        private readonly Button disconnect = new();
        private readonly StackPanel helpers = new() { Spacing = 8 };
        private readonly Dictionary<string, PeerCard> cards = [];
        private readonly HashSet<Flyout> openFlyouts = [];
        private readonly ClusterController controller;
        private string? lastOrigin;
        private string? copiedOrigin;
        private bool copyFailed;
        private bool rendering;

        public ControllerPanel(ClusterController controller)
        {
            this.controller = controller;
            AutomationProperties.SetLiveSetting(state, AutomationLiveSetting.Polite);
            AutomationProperties.SetLiveSetting(broadcastNote, AutomationLiveSetting.Polite);
            AutomationProperties.SetName(local, "Scan on this PC");
            broadcastOrigin.FontFamily = Palette.Mono;
            var disconnectFlyout = new Flyout
            {
                Content = new StackPanel { Spacing = 12, Width = 256, Children = { disconnectPrompt, disconnectConfirm } },
            };
            disconnectConfirm.Click += (_, _) => { disconnectFlyout.Hide(); controller.Disconnect(); };
            disconnect.Flyout = disconnectFlyout;
            TrackFlyout(openFlyouts, disconnectFlyout);
            broadcastCard = Card(new StackPanel
            {
                Spacing = 6,
                Children =
                {
                    Row(new StackPanel { Spacing = 2, Children = { broadcastHeading, broadcastOrigin } }, copyAddress),
                    broadcastNote,
                },
            });
            Root.Children.Add(Row(new StackPanel { Spacing = 2, Children = { state, origin } }, disconnect));
            Root.Children.Add(total);
            Root.Children.Add(hint);
            Root.Children.Add(broadcastCard);
            Root.Children.Add(Card(new StackPanel
            {
                Spacing = 6, Children = { Row(Heading("Scan on this PC"), local), localStats },
            }));
            Root.Children.Add(helpers);
            local.Toggled += (_, _) => { if (!rendering) controller.SetLocal(local.IsOn); };
            copyAddress.Click += (_, _) => CopyAddress();
        }

        public void ClosePopups()
        {
            HideTrackedFlyouts(openFlyouts);
            foreach (var card in cards.Values) card.ClosePopups();
        }

        public void Render(ControllerSnapshot status)
        {
            state.Text = status.Description;
            origin.Text = status.Origin ?? "";
            var leaveLabel = status.Hosting ? "Stop hosting" : "Disconnect";
            disconnect.Content = disconnectConfirm.Content = leaveLabel;
            disconnectPrompt.Text = status.Hosting
                ? "Stop hosting the cluster? This disconnects helpers and cancels any distributed search."
                : "Disconnect from the host? This cancels any distributed search.";
            total.Text = $"All devices · {Stats(status.Rate, status.Tested, status.Matches)}";
            hint.Text = status.Waiting
                ? "Enable this PC or a connected helper to continue."
                : status.Searching ? "Close this panel to see results or cancel the search."
                : "Close this panel and start a search as usual. Local scans use this PC’s worker count and GPU setting.";
            rendering = true;
            try { local.IsOn = status.Local; }
            finally { rendering = false; }
            localStats.Text = Stats(status.LocalRate, status.LocalTested, status.LocalMatches);
            RenderBroadcast(status);

            // Keep controls stable so polling never closes an editor or steals focus.
            foreach (var id in cards.Keys.Except(status.Peers.Select(p => p.Id)).ToArray())
            {
                cards[id].ClosePopups();
                helpers.Children.Remove(cards[id].Root);
                cards.Remove(id);
            }
            foreach (var peer in status.Peers)
            {
                if (!cards.TryGetValue(peer.Id, out var card))
                {
                    cards.Add(peer.Id, card = new PeerCard(controller, peer));
                    helpers.Children.Add(card.Root);
                }
                card.Render(peer, status.Online);
            }
        }

        private void RenderBroadcast(ControllerSnapshot status)
        {
            if (string.IsNullOrEmpty(status.Origin))
            {
                lastOrigin = null;
                copiedOrigin = null;
                copyFailed = false;
                broadcastCard.Visibility = Visibility.Collapsed;
                return;
            }
            if (lastOrigin != status.Origin)
            {
                lastOrigin = status.Origin;
                copiedOrigin = null;
                copyFailed = false;
            }
            broadcastCard.Visibility = Visibility.Visible;
            broadcastHeading.Text = status.Hosting ? "Broadcasting on LAN & Tailnet" : "Cluster host";
            broadcastOrigin.Text = status.Origin;
            var feedback = copyFailed ? "Couldn’t copy. Try again. " : copiedOrigin == status.Origin ? "Address copied. " : "";
            var guidance = status.Hosting
                ? "Helpers on your LAN or Tailnet can discover this PC automatically or join using this address."
                : "Helpers on your private network can join using this address.";
            broadcastNote.Text = $"{feedback}{guidance}";
        }

        private void CopyAddress()
        {
            var address = controller.Status.Origin;
            if (string.IsNullOrEmpty(address)) return;
            try
            {
                var data = new DataPackage();
                data.SetText(address);
                Clipboard.SetContent(data);
                copyFailed = false;
                copiedOrigin = address;
            }
            catch (Exception)
            {
                copyFailed = true;
                copiedOrigin = null;
            }
            RenderBroadcast(controller.Status);
        }
    }

    private static string Stats(double rate, ulong tested, ulong matches) =>
        $"{rate:N1} seeds/s · {tested:N0} tested · {matches:N0} matches";

    private static TextBlock Heading(string text) => new()
    {
        Text = text, Style = ResourceStyle("BodyStrongTextBlockStyle"),
        TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center,
    };

    private static Border Card(UIElement child) => new() { Style = ResourceStyle("SettingsCard"), Child = child };

    private static Grid Row(FrameworkElement left, FrameworkElement right)
    {
        var grid = new Grid { ColumnSpacing = 8 };
        grid.ColumnDefinitions.Add(new ColumnDefinition());
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Grid.SetColumn(right, 1);
        grid.Children.Add(left);
        grid.Children.Add(right);
        return grid;
    }

    private static Button Confirm(string label, string prompt, Action action, out Flyout flyout)
    {
        var confirm = new Button { Content = label, HorizontalAlignment = HorizontalAlignment.Right };
        var popup = new Flyout
        {
            Content = new StackPanel { Spacing = 12, Width = 256, Children = { Caption(prompt), confirm } },
        };
        confirm.Click += (_, _) => { popup.Hide(); action(); };
        flyout = popup;
        return new Button { Content = label, Flyout = popup };
    }

    private static void TrackFlyout(HashSet<Flyout> tracked, Flyout flyout)
    {
        flyout.Opening += (_, _) => tracked.Add(flyout);
        flyout.Closed += (_, _) => tracked.Remove(flyout);
    }

    private static void HideTrackedFlyouts(HashSet<Flyout> tracked)
    {
        foreach (var flyout in tracked.ToArray()) flyout.Hide();
        tracked.Clear();
    }
}
