// SPDX-License-Identifier: GPL-3.0-or-later
using System.Globalization;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace SeedSeeker;

internal static partial class EnvironmentsDialog
{
    private sealed class ControlSetupPanel
    {
        public StackPanel Root { get; } = new() { Spacing = 12 };
        private readonly TextBlock blockedNote = Caption("Finish or cancel the current search before hosting or connecting to a cluster.");
        private readonly Border hostCard;
        private readonly Border externalCard;
        private readonly TextBox hostAddress;
        private readonly TextBox hostPort;
        private readonly TextBlock hostHint = Caption("");
        private readonly Button startHosting = new()
        {
            Content = "Start hosting",
            Style = ResourceStyle("AccentButtonStyle"),
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        private readonly PasswordBox link = new()
        {
            Header = "Private controller URL",
            PlaceholderText = "Paste the link containing #host=",
            PasswordRevealMode = PasswordRevealMode.Hidden,
        };
        private readonly TextBlock destination = Caption("");
        private readonly Button connect = new()
        {
            Content = "Connect as controller",
            Style = ResourceStyle("AccentButtonStyle"),
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        private readonly ClusterController controller;
        private readonly Func<bool> canStart;
        private bool enabled = true;

        public ControlSetupPanel(ClusterController controller, Func<bool> canStart)
        {
            this.controller = controller;
            this.canStart = canStart;
            hostAddress = new TextBox
            {
                Header = "Bind IPv4",
                PlaceholderText = "0.0.0.0 (LAN & Tailnet)",
                Text = ClusterController.DefaultHostAddress,
            };
            hostPort = new TextBox
            {
                Header = "Port",
                PlaceholderText = HostSuggestion.DefaultPort.ToString(CultureInfo.InvariantCulture),
                Text = HostSuggestion.DefaultPort.ToString(CultureInfo.InvariantCulture),
                MaxLength = 5,
            };

            var bindRow = new Grid { ColumnSpacing = 12 };
            bindRow.ColumnDefinitions.Add(new ColumnDefinition());
            bindRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(108) });
            Grid.SetColumn(hostPort, 1);
            bindRow.Children.Add(hostAddress);
            bindRow.Children.Add(hostPort);

            hostCard = Card(new StackPanel
            {
                Spacing = 10,
                Children =
                {
                    Intro("\uE770", "Host on this PC", "Other Seed Seeker apps and CLI workers on your LAN or Tailnet can discover and join this search."),
                    Caption("Use 0.0.0.0 or leave the address blank for all private interfaces. Only private IPv4 peers can join."),
                    bindRow,
                    hostHint,
                    startHosting,
                },
            });

            externalCard = Card(new StackPanel
            {
                Spacing = 10,
                Children =
                {
                    Intro("\uE71B", "Use an external host", "Paste the controller link from the host terminal. The destination appears here before you connect."),
                    link,
                    destination,
                    Caption("Connecting replaces any other controller. Only use a trusted private network. HTTP is unencrypted."),
                    connect,
                },
            });

            Root.Children.Add(blockedNote);
            Root.Children.Add(hostCard);
            Root.Children.Add(externalCard);

            link.KeyDown += (_, e) =>
            {
                if (e.Key == Windows.System.VirtualKey.Enter && connect.IsEnabled)
                {
                    e.Handled = true;
                    Connect();
                }
            };
            hostAddress.TextChanged += (_, _) => Validate();
            hostPort.TextChanged += (_, _) => Validate();
            link.PasswordChanged += (_, _) => Validate();
            startHosting.Click += (_, _) =>
            {
                ClearSecrets();
                if (this.canStart() && ClusterController.TryParsePort(hostPort.Text, out var port))
                    this.controller.Host(hostAddress.Text, port);
            };
            connect.Click += (_, _) => Connect();
        }

        private void Connect()
        {
            if (canStart()) controller.Connect(link.Password);
            ClearSecrets();
        }

        public void ClearSecrets() => link.Password = "";

        public void Render(NetworkRole role, bool allowStart, bool controllerCanConnect)
        {
            hostCard.Visibility = Shown(role == NetworkRole.Host);
            externalCard.Visibility = Shown(role == NetworkRole.Connect);
            enabled = allowStart;
            blockedNote.Visibility = Shown(!controllerCanConnect);
            hostAddress.IsEnabled = hostPort.IsEnabled = link.IsEnabled = allowStart;
            Validate();
        }

        private void Validate()
        {
            var portValid = ClusterController.TryParsePort(hostPort.Text, out _);
            hostHint.Foreground = Palette.Danger;
            hostHint.Text = portValid ? "" : "Enter a port between 1 and 65535.";
            hostHint.Visibility = Shown(!portValid);
            startHosting.IsEnabled = enabled && portValid;

            var text = link.Password.Trim();
            var origin = ClusterController.Destination(text);
            destination.Text = origin is not null
                ? $"Connect to {origin}"
                : "Paste the full controller link from the host terminal.";
            destination.Visibility = Shown(text.Length != 0);
            connect.IsEnabled = enabled && origin is not null;
        }
    }
}
