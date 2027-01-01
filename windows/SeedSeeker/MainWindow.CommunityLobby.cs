// SPDX-License-Identifier: GPL-3.0-or-later
using System.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private void RenderCommunityLobby()
    {
        static Visibility Shown(bool visible) => visible ? Visibility.Visible : Visibility.Collapsed;
        var canJoin = CanStartHelping();
        CommunityRefreshButton.IsEnabled = !communityLoading;
        CommunityLoadingRing.IsActive = communityLoading;
        CommunityLoadingRing.Visibility = Shown(communityLoading);

        var showControllerNotice = controller.Status.Active;
        var showSearchNotice = !showControllerNotice && searchRunning;
        var showError = !showControllerNotice && !showSearchNotice && !string.IsNullOrEmpty(communityLobbyError);
        CommunityNotice.Severity = showError ? InfoBarSeverity.Error : InfoBarSeverity.Informational;
        CommunityNotice.Title = showControllerNotice ? "Cluster controller active"
            : showSearchNotice ? "Local search running" : "Unable to reach lobby";
        CommunityNotice.Message = showControllerNotice
            ? "Disconnect or stop your hosted cluster in Environments before helping a community search."
            : showSearchNotice
                ? "Cancel the running search in Finder before helping a community search."
                : communityLobbyError ?? "";
        CommunityNotice.IsOpen = showControllerNotice || showSearchNotice || showError;
        CommunityNotice.Visibility = Shown(CommunityNotice.IsOpen);

        var visible = VisibleListings();
        var recommended = visible.FirstOrDefault();
        RenderLobbySummary(visible.Count);
        CommunityAutoJoinButton.Visibility = Shown(recommended is not null && !IsHelping());
        CommunityAutoJoinButton.IsEnabled = canJoin && !communityLoading;
        if (recommended is not null) CommunityAutoJoinLabel.Text = $"Help with {recommended.Title}";

        var nextKey = BuildCommunityLobbyKey(visible, canJoin);
        if (!string.Equals(nextKey, communityLobbyKey, StringComparison.Ordinal))
        {
            communityLobbyKey = nextKey;
            CommunitySearchList.Children.Clear();
            foreach (var listing in visible)
                CommunitySearchList.Children.Add(BuildCommunityListingCard(listing, canJoin));
        }
        CommunityEmptyState.Visibility = Shown(!communityLoading && visible.Count == 0 && string.IsNullOrEmpty(communityLobbyError));
    }

    private static string BuildCommunityLobbyKey(IReadOnlyList<PublicSearchListing> listings, bool canJoin)
    {
        var sb = new StringBuilder(listings.Count * 64 + 8).Append(canJoin ? '1' : '0');
        foreach (var l in listings)
            sb.Append('\n').Append(l.Room).Append('|').Append(l.JoinToken).Append('|')
              .Append(l.Title).Append('|').Append(l.Helpers).Append('|').Append(l.Searching ? '1' : '0');
        return sb.ToString();
    }

    private Border BuildCommunityListingCard(PublicSearchListing listing, bool canJoin)
    {
        var row = new Grid { ColumnSpacing = 12 };
        row.ColumnDefinitions.Add(new ColumnDefinition());
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var info = new StackPanel { Spacing = 4, VerticalAlignment = VerticalAlignment.Center };
        info.Children.Add(new TextBlock
        {
            Text = listing.Title, Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"],
            TextWrapping = TextWrapping.Wrap, MaxLines = 3, TextTrimming = TextTrimming.CharacterEllipsis,
        });
        var meta = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        meta.Children.Add(Palette.Tag(
            listing.Searching ? "Searching" : "Waiting",
            listing.Searching ? Palette.Green : ThemeBrush("TextFillColorSecondaryBrush", Microsoft.UI.Colors.Gray),
            listing.Searching ? Palette.GreenFill : ThemeBrush("SubtleFillColorSecondaryBrush", Microsoft.UI.Colors.Transparent)));
        meta.Children.Add(new TextBlock
        {
            Text = listing.Helpers == 1 ? "1 helper" : $"{listing.Helpers} helpers",
            Style = (Style)Application.Current.Resources["Caption"], VerticalAlignment = VerticalAlignment.Center,
        });
        info.Children.Add(meta);

        var helpButton = new Button { Content = "Help", IsEnabled = canJoin, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(helpButton, $"Help {listing.Title}");
        helpButton.Click += (_, _) => JoinCommunityListing(listing);
        ToolTipService.SetToolTip(info, listing.Title);
        Grid.SetColumn(helpButton, 1);
        row.Children.Add(info);
        row.Children.Add(helpButton);
        return new Border { Style = (Style)Application.Current.Resources["SettingsCard"], Child = row };
    }

    private void RenderCommunityShareLink()
    {
        var text = CommunityShareLink.Password.Trim();
        var host = ClusterHelper.Destination(text);
        CommunityShareLink.IsEnabled = !IsHelping() && !controller.Status.Active && !searchRunning;
        CommunityShareLinkHint.Text = host switch
        {
            null => "Paste a cluster join link or LAN/Tailnet address.",
            _ when host.StartsWith("http://", StringComparison.OrdinalIgnoreCase) => $"Host · {host} — unencrypted HTTP host. Only connect on a private network you trust.",
            _ when !string.Equals(host, CommunityLobby.DefaultOrigin, StringComparison.OrdinalIgnoreCase) => $"Host · {host} — third-party host. Only connect if you trust this host.",
            _ => $"Host · {host}",
        };
        CommunityShareLinkHint.Visibility = text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        CommunityJoinLinkButton.IsEnabled = CanStartHelping() && host is not null;
    }
}
