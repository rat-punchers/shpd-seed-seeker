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
        private readonly Button pair = new() { Content = "Pair device", Style = ResourceStyle("AccentButtonStyle") };
        private readonly Button copy = new() { Content = "Copy link" };
        private readonly Button revoke = new() { Content = "Revoke link" };
        private readonly TextBlock invitation = Caption("");
        private readonly ToggleSwitch local = new() { Style = ResourceStyle("CompactToggle") };
        private readonly TextBlock localStats = Caption("");
        private readonly StackPanel helpers = new() { Spacing = 8 };
        private readonly Dictionary<string, PeerCard> cards = [];
        private readonly ClusterController controller;
        private long? copiedExpiry;
        private bool copyFailed;

        public ControllerPanel(ClusterController controller)
        {
            this.controller = controller;
            AutomationProperties.SetLiveSetting(state, AutomationLiveSetting.Polite);
            AutomationProperties.SetLiveSetting(invitation, AutomationLiveSetting.Polite);
            AutomationProperties.SetName(local, "Scan on this PC");
            var disconnect = Confirm("Disconnect", "Disconnect from the host? This cancels any distributed search.", controller.Disconnect);
            Root.Children.Add(Row(new StackPanel { Spacing = 2, Children = { state, origin } }, disconnect));
            Root.Children.Add(total);
            Root.Children.Add(hint);
            Root.Children.Add(new WrapPanel { Spacing = 8, LineSpacing = 8, Children = { pair, copy, revoke } });
            Root.Children.Add(invitation);
            Root.Children.Add(Card(new StackPanel
            {
                Spacing = 6, Children = { Row(Heading("Scan on this PC"), local), localStats },
            }));
            Root.Children.Add(helpers);
            local.Toggled += (_, _) => controller.SetLocal(local.IsOn);
            pair.Click += (_, _) =>
            {
                controller.Invite();
                if (pair.IsEnabled && pair.Visibility == Visibility.Visible)
                {
                    pair.IsEnabled = false;
                    invitation.Text = "Creating a one-time helper link…";
                }
            };
            copy.Click += (_, _) => CopyInvitation();
            revoke.Click += (_, _) => controller.Revoke();
        }

        public void Render(ControllerSnapshot status)
        {
            state.Text = status.Description;
            origin.Text = status.Origin ?? "";
            total.Text = $"All devices · {Stats(status.Rate, status.Tested, status.Matches)}";
            hint.Text = status.Waiting
                ? "Enable this PC or a connected helper to continue."
                : status.Searching ? "Close this panel to see results or cancel the search."
                : "Close this panel and start a search as usual. New searches use the cluster’s CPU workers.";
            local.IsOn = status.Local;
            localStats.Text = Stats(status.LocalRate, status.LocalTested, status.LocalMatches);
            RenderInvitation(status);

            // Keep controls stable so polling never closes an editor or steals focus.
            foreach (var id in cards.Keys.Except(status.Peers.Select(p => p.Id)).ToArray())
            {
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

        private static long Now => DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();

        private void RenderInvitation(ControllerSnapshot status)
        {
            var now = Now;
            var invite = status.InvitationAt(now);
            pair.Visibility = Shown(invite is null);
            pair.IsEnabled = status.Online && status.Peers.Length < 16;
            copy.Visibility = revoke.Visibility = Shown(invite is not null);
            if (invite is null)
            {
                copiedExpiry = null;
                copyFailed = false;
                invitation.Text = status.Peers.Length >= 16
                    ? "The cluster is full. Forget a helper to pair a new device."
                    : "Invite only trusted helpers. They receive the query and seed ranges.";
                return;
            }
            var expiry = DateTimeOffset.FromUnixTimeMilliseconds(invite.ExpiresAt).ToLocalTime();
            var feedback = copyFailed ? "Couldn’t copy. Try again. " : copiedExpiry == invite.ExpiresAt ? "Copied. " : "";
            invitation.Text = $"{feedback}One-time helper link expires at {expiry:T}.";
        }

        private void CopyInvitation()
        {
            controller.Poll();
            if (controller.Status.InvitationAt(Now) is not { } invite) return;
            try
            {
                var data = new DataPackage();
                data.SetText(invite.Link);
                copyFailed = !Clipboard.SetContentWithOptions(data, new ClipboardContentOptions
                {
                    IsAllowedInHistory = false, IsRoamable = false,
                });
            }
            catch (Exception) { copyFailed = true; }
            copiedExpiry = copyFailed ? null : invite.ExpiresAt;
            RenderInvitation(controller.Status);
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

    private static Button Confirm(string label, string prompt, Action action)
    {
        var confirm = new Button { Content = label, HorizontalAlignment = HorizontalAlignment.Right };
        var flyout = new Flyout
        {
            Content = new StackPanel { Spacing = 12, Width = 256, Children = { Caption(prompt), confirm } },
        };
        confirm.Click += (_, _) => { flyout.Hide(); action(); };
        return new Button { Content = label, Flyout = flyout };
    }
}
