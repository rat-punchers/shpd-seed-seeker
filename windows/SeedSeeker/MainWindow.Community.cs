// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private ClusterHelper? communityHelper;
    private DispatcherTimer? communityPollTimer;
    private CancellationTokenSource? communityFetchCts;
    private IReadOnlyList<PublicSearchListing> communityListings = [];
    private string? communityActiveTitle, communityLobbyError, communityLastClearedError, communityDismissedError, communityLobbyKey;
    private bool communityLoading, communityLoadedOnce, clearingCommunityLink, communityWasHelping, communityControllerWasActive;

    private void InitializeCommunity()
    {
        communityHelper = new ClusterHelper();
        InitializeGuild();
        ConfigureCommunity();
        communityPollTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        communityPollTimer.Tick += CommunityPollTimer_Tick;

        CommunityDeviceName.MaxLength = ClusterHelper.NameLimit;
        CommunityDeviceName.Text = "Windows PC";
        CommunityWorkerLimit.Minimum = 1;
        CommunityWorkerLimit.Maximum = communityHelper.WorkerLimit;
        CommunityWorkerLimit.Value = Math.Clamp(workers, 1, communityHelper.WorkerLimit);
        CommunityHelperError.IsClosable = true;
        CommunityHelperError.CloseButtonClick += (_, _) =>
        {
            communityDismissedError = communityHelper?.Status.Error;
            RenderCommunityHelper();
        };

        controller.Changed += RenderCommunityState;
        Closed += (_, _) =>
        {
            ClearCommunityShareLink();
            controller.Changed -= RenderCommunityState;
            communityPollTimer.Tick -= CommunityPollTimer_Tick;
            communityPollTimer.Stop();
            communityFetchCts?.Cancel();
            communityFetchCts?.Dispose();
            communityFetchCts = null;
            communityGuild?.Dispose();
            communityHelper.Dispose();
        };
        RenderCommunityState();
    }

    private void ClearCommunityShareLink()
    {
        if (CommunityShareLink is null || CommunityShareLink.Password.Length == 0) return;
        clearingCommunityLink = true;
        try { CommunityShareLink.Password = ""; }
        finally { clearingCommunityLink = false; }
    }

    private void CommunityPollTimer_Tick(object? sender, object e)
    {
        if (windowClosed || communityHelper is null) { communityPollTimer?.Stop(); return; }
        communityHelper.Poll();
        communityGuild?.Poll();
        RenderCommunityState();
    }

    private void WorkspaceTabs_SelectionChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        if (FinderWorkspace is null || CommunityWorkspace is null) return;
        var isCommunity = ReferenceEquals(sender.SelectedItem, CommunityTab);
        FinderWorkspace.Visibility = isCommunity ? Visibility.Collapsed : Visibility.Visible;
        CommunityWorkspace.Visibility = isCommunity ? Visibility.Visible : Visibility.Collapsed;
        CommunityStatus.Visibility = CommunityWorkspace.Visibility;
        StatusBarText.Visibility = FinderWorkspace.Visibility;
        if (!isCommunity) { ClearCommunityShareLink(); return; }

        CancelDrag();
        RenderCommunityState();
        if (!communityLoadedOnce && !communityLoading && !IsGuildActive()) _ = RefreshCommunityLobbyAsync();
    }

    private void RefreshCommunityAfterEnvironments()
    {
        if (windowClosed) return;
        communityHelper?.Poll();
        communityGuild?.Poll();
        if (communityHelper?.Status.CanJoin == true) communityActiveTitle = null;
        RenderCommunityState();
        UpdateStartButtonState();
    }

    private void CommunityRefresh_Click(object sender, RoutedEventArgs e) => _ = RefreshCommunityLobbyAsync();

    private void CommunityJoinLink_Click(object sender, RoutedEventArgs e)
    {
        var link = CommunityShareLink.Password.Trim();
        ClearCommunityShareLink();
        if (ClusterHelper.Destination(link) is { } origin) JoinCommunityLink(link, origin);
        else RenderCommunityState();
    }

    private void CommunityShareLink_PasswordChanged(object sender, RoutedEventArgs e)
    {
        if (clearingCommunityLink) return;
        if (!string.IsNullOrEmpty(communityHelper?.Status.Error))
            communityDismissedError = communityHelper.Status.Error;
        RenderCommunityState();
    }

    private void CommunityShareLink_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter || !CommunityJoinLinkButton.IsEnabled) return;
        e.Handled = true;
        CommunityJoinLink_Click(sender, e);
    }

    private void CommunityStop_Click(object sender, RoutedEventArgs e)
    {
        communityHelper?.Stop();
        communityActiveTitle = null;
        RenderCommunityState();
    }

    private void CommunityInputs_Changed(object sender, TextChangedEventArgs e) => RenderCommunityState();

    private void CommunityWorkerLimit_ValueChanged(NumberBox sender, NumberBoxValueChangedEventArgs args) =>
        RenderCommunityState();

    private async Task RefreshCommunityLobbyAsync()
    {
        if (windowClosed || IsGuildActive()) return;
        communityFetchCts?.Cancel();
        communityFetchCts?.Dispose();
        var cts = new CancellationTokenSource();
        communityFetchCts = cts;
        communityLoading = true;
        communityLobbyError = null;
        RenderCommunityLobby();
        try
        {
            var listings = await CommunityLobby.FetchAsync(ct: cts.Token);
            if (windowClosed || !ReferenceEquals(communityFetchCts, cts)) return;
            communityListings = listings;
            lastLobbyRefresh = DateTime.Now;
            communityLoadedOnce = true;
            communityLobbyError = null;
        }
        catch (OperationCanceledException) { return; }
        catch (Exception ex)
        {
            if (windowClosed || !ReferenceEquals(communityFetchCts, cts)) return;
            communityLobbyError = $"Could not load public searches: {ex.Message}";
        }
        finally
        {
            if (!windowClosed && ReferenceEquals(communityFetchCts, cts))
            {
                communityLoading = false;
                RenderCommunityLobby();
            }
        }
    }

    private void JoinCommunityListing(PublicSearchListing listing)
    {
        ClearCommunityShareLink();
        JoinCommunityLink(CommunityLobby.JoinLink(CommunityLobby.Origin, listing), listing.Title);
    }

    private void JoinCommunityLink(string link, string title)
    {
        if (windowClosed || communityHelper is null || !CanUseCommunity()) return;
        if (!TryGetCommunityWorkerCount(out var count) || !ClusterHelper.ValidName(CommunityDeviceName.Text)) return;
        communityDismissedError = null;
        communityLastClearedError = null;
        communityActiveTitle = title;
        communityHelper.Join(link, CommunityDeviceName.Text, count);
        RenderCommunityState();
    }

    private bool TryGetCommunityWorkerCount(out int count)
    {
        count = 0;
        if (communityHelper is null || double.IsNaN(CommunityWorkerLimit.Value)) return false;
        var rounded = (int)Math.Round(CommunityWorkerLimit.Value);
        if (rounded != CommunityWorkerLimit.Value || rounded < 1 || rounded > communityHelper.WorkerLimit) return false;
        count = rounded;
        return true;
    }

    private void RenderCommunityState()
    {
        if (windowClosed || communityHelper is null) return;
        if (IsHelping() || IsGuildActive())
        {
            if (communityPollTimer is { IsEnabled: false }) communityPollTimer.Start();
        }
        else communityPollTimer?.Stop();

        CommunityColumns.Visibility = Shown(!IsHelping() && !IsGuildActive());
        RenderGuild();
        if (IsGuildActive())
        {
            CommunityNotice.Visibility = CommunityHelperCard.Visibility = Visibility.Collapsed;
            CommunityJoinLinkButton.IsEnabled = CommunityShareLink.IsEnabled = false;
            return;
        }
        RenderCommunityHelper();
        RenderCommunityLobby();
        RenderCommunityShareLink();
    }

    private void RenderCommunityHelper()
    {
        static Visibility Shown(bool visible) => visible ? Visibility.Visible : Visibility.Collapsed;
        var status = communityHelper!.Status;
        var helping = !status.CanJoin;

        var currentError = string.IsNullOrEmpty(status.Error) ? null : status.Error;
        if (helping && !communityWasHelping) ClearCommunityShareLink();
        if (currentError is not null && !string.Equals(currentError, communityLastClearedError, StringComparison.Ordinal))
        {
            ClearCommunityShareLink();
            communityLastClearedError = currentError;
            communityDismissedError = null;
        }
        else if (currentError is null)
        {
            communityLastClearedError = null;
            communityDismissedError = null;
        }
        if (controller.Status.Active && !communityControllerWasActive) ClearCommunityShareLink();
        communityControllerWasActive = controller.Status.Active;
        if (helping != communityWasHelping)
        {
            communityWasHelping = helping;
            UpdateStartButtonState();
        }

        var showError = currentError is not null && !string.Equals(currentError, communityDismissedError, StringComparison.Ordinal);
        CommunityHelperCard.Visibility = Shown(helping || showError);
        CommunityStopButton.Visibility = CommunityHelperMetrics.Visibility = CommunityHelperDivider.Visibility = Shown(helping);

        CommunityHelperTitle.Text = !string.IsNullOrWhiteSpace(communityActiveTitle)
            ? communityActiveTitle
            : !string.IsNullOrWhiteSpace(status.Name) ? status.Name : "Community helper";
        CommunityHelperState.Text = helping && !string.IsNullOrWhiteSpace(status.Name)
            ? $"{status.Description} · {status.Name}"
            : status.Description;
        CommunityHelperDivider.Maximum = Math.Max(1, status.Capacity);
        CommunityHelperDivider.Value = Math.Clamp(status.Active, 0, Math.Max(1, status.Capacity));
        CommunityHelperRate.Text = status.Rate.ToString("N1");
        CommunityHelperTested.Text = status.Tested.ToString("N0");
        CommunityHelperMatches.Text = status.Matches.ToString("N0");
        CommunityHelperWorkers.Text = $"{status.Active} of {status.Workers} assigned (limit {status.Capacity})";
        CommunityHelperHint.Visibility = Shown(helping);
        CommunityHelperHint.Text = status.Active == 0
            ? "Waiting for the host to start a search."
            : "Stop helping to start a local search.";

        CommunityStatus.Text = helping ? $"{status.Description} · {status.Active} of {status.Capacity} workers"
            : controller.Status.Active ? controller.Status.Description : searchRunning ? "Local search running" : "F5 to refresh";
        CommunityHelperError.Title = status.Description;
        CommunityHelperError.Message = currentError ?? "";
        CommunityHelperError.IsOpen = showError;
        CommunityHelperError.Visibility = Shown(showError);

        RenderDeviceBudget(CanUseCommunity());
    }

    private void UpdateStartButtonState()
    {
        if (controller.Find is { } run)
        {
            StartButton.IsEnabled = !run.Cancelled;
            ToolTipService.SetToolTip(StartButton, null);
            return;
        }
        StartButton.IsEnabled = query.HasRequirements && !IsHelping() && !IsGuildActive();
        ToolTipService.SetToolTip(StartButton, IsGuildActive()
            ? "Stop volunteering for Seed Guild before starting a local search."
            : IsHelping() ? "Stop helping a community search before starting a local search." : null);
    }

    private bool IsHelping() => communityHelper is not null && !communityHelper.Status.CanJoin;

    private bool CanUseCommunity() => !IsHelping() && !IsGuildActive() && controller.CanConnect;

    private bool CanStartHelping() =>
        CanUseCommunity() &&
        ClusterHelper.ValidName(CommunityDeviceName.Text) &&
        TryGetCommunityWorkerCount(out _);
}
