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
        private readonly TextBox hostAddress;
        private readonly TextBox hostPort;
        private readonly TextBlock hostHint = Caption("");
        private readonly Button startHosting = new()
        {
            Content = "Start hosting",
            Style = ResourceStyle("AccentButtonStyle"),
            HorizontalAlignment = HorizontalAlignment.Left,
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
            Content = "Connect",
            HorizontalAlignment = HorizontalAlignment.Left,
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

            var hostCard = Card(new StackPanel
            {
                Spacing = 10,
                Children =
                {
                    Heading("Host on this PC"),
                    Caption("Broadcast an open cluster on your LAN and Tailnet (private IPv4 peers only) so other Seed Seeker apps or CLI workers can discover and join it. Leave Bind IPv4 as 0.0.0.0 or blank for all private interfaces."),
                    bindRow,
                    hostHint,
                    startHosting,
                },
            });

            var externalCard = Card(new StackPanel
            {
                Spacing = 10,
                Children =
                {
                    Heading("Or connect to an external host"),
                    Caption("Connect to an external Bun web host or HTTPS reverse proxy using the link printed by the host terminal."),
                    link,
                    destination,
                    Caption("Connecting replaces any other controller. Only use a trusted private network. HTTP is unencrypted."),
                    connect,
                },
            });

            Root.Children.Add(blockedNote);
            Root.Children.Add(hostCard);
            Root.Children.Add(externalCard);

            hostAddress.TextChanged += (_, _) => Validate();
            hostPort.TextChanged += (_, _) => Validate();
            link.PasswordChanged += (_, _) => Validate();
            startHosting.Click += (_, _) =>
            {
                ClearSecrets();
                if (this.canStart() && ClusterController.TryParsePort(hostPort.Text, out var port))
                    this.controller.Host(hostAddress.Text, port);
            };
            connect.Click += (_, _) =>
            {
                if (this.canStart()) this.controller.Connect(link.Password);
                link.Password = "";
            };
        }

        public void ClearSecrets() => link.Password = "";

        public void Render(bool allowStart, bool controllerCanConnect)
        {
            enabled = allowStart;
            blockedNote.Visibility = Shown(!controllerCanConnect);
            hostAddress.IsEnabled = hostPort.IsEnabled = link.IsEnabled = allowStart;
            Validate();
        }

        private void Validate()
        {
            var portValid = ClusterController.TryParsePort(hostPort.Text, out _);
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
