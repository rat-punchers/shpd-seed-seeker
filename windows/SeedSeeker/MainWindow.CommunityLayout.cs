// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private DateTime? lastLobbyRefresh;

    private void ConfigureCommunity()
    {
        CommunityColumns.SizeChanged += (_, args) =>
        {
            var sideBySide = args.NewSize.Width >= 780;
            CommunitySideWidth.Width = new GridLength(sideBySide ? 340 : 0);
            CommunityColumns.ColumnSpacing = sideBySide ? 20 : 0;
            Grid.SetColumn(CommunityDevice, sideBySide ? 1 : 0);
            Grid.SetRow(CommunityDevice, sideBySide ? 0 : 1);
        };
        CommunityFilter.TextChanged += (_, _) => RenderCommunityLobby();
        CommunityActiveOnly.Click += (_, _) => RenderCommunityLobby();
        var refresh = new KeyboardAccelerator { Key = VirtualKey.F5 };
        refresh.Invoked += (sender, args) =>
        {
            if (CommunityWorkspace.Visibility != Visibility.Visible || dialogs.IsOpen || windowClosed) return;
            args.Handled = true;
            if (IsGuildActive())
            {
                communityGuild?.Poll();
                RenderCommunityState();
            }
            else if (!communityLoading && !IsHelping()) _ = RefreshCommunityLobbyAsync();
        };
        Root.KeyboardAccelerators.Add(refresh);
    }

    private IReadOnlyList<PublicSearchListing> VisibleListings() =>
        NetworkPresentation.Filter(communityListings, CommunityFilter.Text, CommunityActiveOnly.IsChecked == true);

    private void RenderLobbySummary(int shown)
    {
        var filtering = CommunityActiveOnly.IsChecked == true || !string.IsNullOrWhiteSpace(CommunityFilter.Text);
        var available = communityListings.Count;
        CommunityFilters.Visibility = Shown(available > 0 || filtering);
        CommunityClearFilters.Visibility = Shown(filtering && shown == 0 && !communityLoading);
        CommunitySummary.Text = communityLoading ? "Checking for searches…"
            : communityLobbyError is not null && available == 0 ? "Refresh to try again"
            : NetworkPresentation.LobbySummary(shown, available, filtering, lastLobbyRefresh);
    }

    private void CommunityClearFilters_Click(object sender, RoutedEventArgs e)
    {
        CommunityActiveOnly.IsChecked = false;
        CommunityFilter.Text = "";
        RenderCommunityLobby();
        if (CommunityFilters.Visibility == Visibility.Visible) CommunityFilter.Focus(FocusState.Keyboard);
        else CommunityRefreshButton.Focus(FocusState.Keyboard);
    }

    private void FocusCommunityInput(Control field)
    {
        if (IsHelping() || IsGuildActive() || !field.IsEnabled ||
            (field == CommunityFilter && CommunityFilters.Visibility != Visibility.Visible)) return;
        field.Focus(FocusState.Keyboard);
        if (field is TextBox filter) filter.SelectAll();
        else if (field is PasswordBox link) link.SelectAll();
        field.StartBringIntoView();
    }

    private void RenderDeviceBudget(bool enabled)
    {
        if (communityHelper is null) return;
        var maximum = communityHelper.WorkerLimit;
        CommunityHalf.IsEnabled = CommunityMax.IsEnabled = enabled && maximum > 1;
        CommunityDeviceName.IsEnabled = CommunityWorkerLimit.IsEnabled = enabled;
        var valid = TryGetCommunityWorkerCount(out var assigned);
        CommunityLoad.Maximum = maximum;
        CommunityLoad.Value = valid ? assigned : 0;
        var warning = NetworkPresentation.DeviceWarning(CommunityDeviceName.Text, valid);
        CommunityBudget.Text = warning ?? (assigned == maximum
            ? $"All {maximum} available workers. Other apps may run slower."
            : $"{assigned} of {maximum} workers · {maximum - assigned} left for other apps");
        if (warning is not null) CommunityBudget.Foreground = Palette.Danger;
        else CommunityBudget.ClearValue(TextBlock.ForegroundProperty);
    }

    private void CommunityHalf_Click(object sender, RoutedEventArgs e) =>
        CommunityWorkerLimit.Value = NetworkPresentation.Half(communityHelper!.WorkerLimit);

    private void CommunityMax_Click(object sender, RoutedEventArgs e) =>
        CommunityWorkerLimit.Value = communityHelper!.WorkerLimit;
}
