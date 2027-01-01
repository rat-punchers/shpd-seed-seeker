// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace SeedSeeker;

internal static partial class EnvironmentsDialog
{
    private sealed class HelpSetupPanel
    {
        public StackPanel Root { get; } = new() { Spacing = 12 };
        private readonly ClusterHelper helper;
        private readonly Action<string?> onJoin;
        private readonly TextBox name;
        private readonly ComboBox limit;
        private readonly Button refresh = new() { Content = "Refresh" };
        private readonly ProgressBar scan = new() { Visibility = Visibility.Collapsed };
        private readonly TextBlock nameWarning = Caption("Enter a device name of 1 to 40 characters.");
        private readonly TextBlock blocked = Caption("Finish or cancel the current search before helping.");
        private readonly TextBlock nearbyStatus = Caption("");
        private readonly StackPanel hostsList = new() { Spacing = 8 };
        private readonly TextBox address = new()
        {
            Header = "Join by address",
            PlaceholderText = "192.168.1.20:46003",
        };
        private readonly TextBlock destination = Caption("");
        private readonly Button joinManual = new()
        {
            Content = "Join as helper",
            HorizontalAlignment = HorizontalAlignment.Left,
            VerticalAlignment = VerticalAlignment.Bottom,
        };
        private readonly List<Button> joinButtons = [];
        private IReadOnlyList<DiscoveredHost>? renderedHosts;
        private bool enabled = true;

        public HelpSetupPanel(ClusterHelper helper, Action<string?> onJoin, Action onRefresh)
        {
            this.helper = helper;
            this.onJoin = onJoin;
            name = new TextBox
            {
                Header = "Device name",
                MaxLength = ClusterHelper.NameLimit,
                Text = helper.DeviceName,
            };
            limit = new ComboBox
            {
                Header = "CPU limit",
                HorizontalAlignment = HorizontalAlignment.Stretch,
                ItemsSource = Enumerable.Range(1, helper.WorkerLimit)
                    .Select(n => n == 1 ? "1 worker" : $"{n} workers").ToArray(),
                SelectedIndex = Math.Clamp(helper.Capacity - 1, 0, helper.WorkerLimit - 1),
            };
            var options = new Grid { ColumnSpacing = 12 };
            options.ColumnDefinitions.Add(new ColumnDefinition());
            options.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Grid.SetColumn(limit, 1);
            options.Children.Add(name);
            options.Children.Add(limit);

            AutomationProperties.SetLiveSetting(nearbyStatus, AutomationLiveSetting.Polite);

            var nearbySection = new StackPanel
            {
                Spacing = 8,
                Children =
                {
                    Row(Heading("Nearby controllers"), refresh),
                    scan,
                    nearbyStatus,
                    hostsList,
                },
            };

            var manualCard = Card(new StackPanel
            {
                Spacing = 10,
                Children =
                {
                    Row(address, joinManual),
                    destination,
                },
            });

            var warning = Caption("Only join a host you trust on a private network. It can use this PC’s CPU up to your limit and receive matches. HTTP is unencrypted.");
            nameWarning.Foreground = Palette.Danger;
            Root.Children.Add(Intro("\uE716", "Offer this PC’s spare CPU", "Choose how many workers to share, then select a controller or enter its address."));
            Root.Children.Add(blocked);
            Root.Children.Add(options);
            Root.Children.Add(nameWarning);
            Root.Children.Add(warning);
            Root.Children.Add(nearbySection);
            Root.Children.Add(manualCard);

            refresh.Click += (_, _) => onRefresh();
            name.TextChanged += (_, _) => { helper.DeviceName = name.Text; Validate(); };
            limit.SelectionChanged += (_, _) => helper.Capacity = limit.SelectedIndex + 1;
            address.TextChanged += (_, _) => { helper.Address = address.Text; Validate(); };
            address.KeyDown += (_, e) =>
            {
                if (e.Key == Windows.System.VirtualKey.Enter && joinManual.IsEnabled)
                {
                    e.Handled = true;
                    JoinWith(null);
                }
            };
            joinManual.Click += (_, _) => JoinWith(null);
        }

        public void Render(bool allowJoin)
        {
            enabled = allowJoin;
            blocked.Visibility = Shown(!allowJoin);
            scan.IsIndeterminate = helper.Discovering;
            scan.Visibility = Shown(helper.Discovering);
            name.IsEnabled = limit.IsEnabled = address.IsEnabled = allowJoin;
            refresh.IsEnabled = allowJoin && !helper.Discovering;

            if (helper.Discovering)
            {
                nearbyStatus.Text = "Scanning LAN & Tailnet…";
                nearbyStatus.Visibility = Visibility.Visible;
            }
            else if (helper.DiscoveredHosts.Count == 0)
            {
                nearbyStatus.Text = "No controllers found on your LAN or Tailnet. Start hosting on the controlling device or enter its address below.";
                nearbyStatus.Visibility = Visibility.Visible;
            }
            else
            {
                nearbyStatus.Visibility = Visibility.Collapsed;
            }

            if (!ReferenceEquals(renderedHosts, helper.DiscoveredHosts))
            {
                renderedHosts = helper.DiscoveredHosts;
                RebuildHosts(renderedHosts);
            }
            hostsList.Visibility = Shown(helper.DiscoveredHosts.Count > 0);
            Validate();
        }

        private void RebuildHosts(IReadOnlyList<DiscoveredHost> hosts)
        {
            hostsList.Children.Clear();
            joinButtons.Clear();
            foreach (var host in hosts)
            {
                var originText = Caption(host.Origin);
                originText.FontFamily = Palette.Mono;
                var info = new StackPanel
                {
                    Spacing = 2,
                    Children =
                    {
                        Heading(host.Name),
                        originText,
                        Caption($"{host.SourceLabel} · {host.PeerSummary}"),
                    },
                };
                FrameworkElement action;
                if (host.Compatible)
                {
                    var join = new Button
                    {
                        Content = "Join",
                        Style = ResourceStyle("AccentButtonStyle"),
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    AutomationProperties.SetName(join, $"Join {host.Name}");
                    join.Click += (_, _) => JoinWith(host.Origin);
                    joinButtons.Add(join);
                    action = join;
                }
                else
                {
                    var badge = new Button
                    {
                        Content = "Incompatible",
                        IsEnabled = false,
                        VerticalAlignment = VerticalAlignment.Center,
                    };
                    ToolTipService.SetToolTip(badge, "This host is running a different Seed Seeker or SHPD version.");
                    AutomationProperties.SetName(badge, $"{host.Name} is incompatible");
                    action = badge;
                }
                hostsList.Children.Add(Card(Row(info, action)));
            }
        }

        private void JoinWith(string? addressOverride)
        {
            helper.Address = address.Text;
            helper.DeviceName = name.Text;
            helper.Capacity = limit.SelectedIndex + 1;
            onJoin(addressOverride);
        }

        private void Validate()
        {
            var validName = ClusterHelper.ValidName(name.Text);
            nameWarning.Visibility = Shown(!validName);
            foreach (var button in joinButtons) button.IsEnabled = enabled && validName;

            var text = address.Text.Trim();
            var target = ClusterHelper.Destination(text);
            destination.Text = target is not null
                ? $"Connect to {target}"
                : "Enter a LAN or Tailnet IPv4 address (e.g. 192.168.1.20:46003) or HTTPS origin.";
            destination.Visibility = Shown(text.Length != 0);
            joinManual.IsEnabled = enabled && target is not null && validName;
        }
    }
}
