// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private GuildVolunteer? communityGuild;
    private VolunteerSchedule guildDraft = VolunteerSchedule.Default;
    private bool syncingGuildControls, communityWasVolunteering;

    private bool IsGuildActive() => communityGuild is { Status.IsActive: true };

    private bool CanStartGuild() =>
        communityGuild is { CanStart: true } && guildDraft.IsValid && CanUseCommunity();

    private void InitializeGuild()
    {
        communityGuild = new GuildVolunteer();
        guildDraft = communityGuild.Schedule;
        foreach (var day in VolunteerSchedule.AllDays)
        {
            var button = new ToggleButton
            {
                Content = VolunteerSchedule.DayShortLabel(day),
                Tag = day,
                Padding = new Thickness(6, 5, 6, 5),
                MinWidth = 42,
            };
            button.Checked += (_, _) => ApplyGuildSchedule();
            button.Unchecked += (_, _) => ApplyGuildSchedule();
            CommunityGuildDays.Children.Add(button);
        }
        CommunityGuildError.CloseButtonClick += (_, _) =>
        {
            communityGuild.ClearError();
            RenderCommunityState();
        };
        SyncGuildControls();
    }

    private void SyncGuildControls()
    {
        if (communityGuild is null) return;
        syncingGuildControls = true;
        try
        {
            CommunityGuildWorkers.Maximum = communityGuild.WorkerLimit;
            CommunityGuildWorkers.Value = communityGuild.Workers;
            CommunityGuildLimit.IsOn = guildDraft.Enabled;
            foreach (var day in CommunityGuildDays.Children.OfType<ToggleButton>())
                day.IsChecked = guildDraft.Days.Contains((string)day.Tag);
            CommunityGuildFrom.SelectedTime = VolunteerSchedule.ToTimeSpan(guildDraft.Start);
            CommunityGuildUntil.SelectedTime = VolunteerSchedule.ToTimeSpan(guildDraft.End);
        }
        finally { syncingGuildControls = false; }
    }

    private void CommunityGuildWorkers_ValueChanged(NumberBox sender, NumberBoxValueChangedEventArgs args)
    {
        if (syncingGuildControls || communityGuild is null) return;
        if (double.IsFinite(args.NewValue) && args.NewValue == Math.Truncate(args.NewValue))
            communityGuild.SetWorkers((int)args.NewValue);
        SyncGuildControls();
        RenderCommunityState();
    }

    private void CommunityGuildLimit_Toggled(object sender, RoutedEventArgs e) => ApplyGuildSchedule();

    private void CommunityGuildTime_Changed(TimePicker sender, TimePickerSelectedValueChangedEventArgs args) =>
        ApplyGuildSchedule();

    private void CommunityGuildPreset_Click(object sender, RoutedEventArgs e) =>
        ApplyGuildSchedule(((Button)sender).Tag switch
        {
            "weekdays" => VolunteerSchedule.Weekdays,
            "weekends" => VolunteerSchedule.Weekends,
            _ => VolunteerSchedule.AllDays,
        });

    private void ApplyGuildSchedule(string[]? preset = null)
    {
        if (syncingGuildControls || communityGuild is null) return;
        var days = preset ?? CommunityGuildDays.Children.OfType<ToggleButton>()
            .Where(day => day.IsChecked == true).Select(day => (string)day.Tag).ToArray();
        var enabled = CommunityGuildLimit.IsOn;
        if (!enabled && days.Length == 0) days = communityGuild.Schedule.Days;
        var start = CommunityGuildFrom.SelectedTime ?? CommunityGuildFrom.Time;
        var end = CommunityGuildUntil.SelectedTime ?? CommunityGuildUntil.Time;
        guildDraft = new(enabled, days, VolunteerSchedule.FromTimeSpan(start), VolunteerSchedule.FromTimeSpan(end));

        // Keep an empty selection in the editor only. A worker change also saves the schedule.
        var saved = communityGuild.Schedule;
        if (guildDraft.IsValid && (saved.Enabled != enabled || saved.Start != guildDraft.Start ||
            saved.End != guildDraft.End || !saved.Days.SequenceEqual(days)))
            communityGuild.SetSchedule(guildDraft);
        SyncGuildControls();
        RenderCommunityState();
    }

    private void CommunityGuildStart_Click(object sender, RoutedEventArgs e)
    {
        if (windowClosed || !CanStartGuild()) return;
        ClearCommunityShareLink();
        communityGuild!.Start();
        RenderCommunityState();
    }

    private void CommunityGuildStop_Click(object sender, RoutedEventArgs e)
    {
        communityGuild?.Stop();
        RenderCommunityState();
    }

    private void RenderGuild()
    {
        if (communityGuild is null) return;
        var status = communityGuild.Status;
        var active = status.IsActive;
        if (active != communityWasVolunteering)
        {
            communityWasVolunteering = active;
            // Share one editor so an in-progress schedule survives a session transition.
            var source = active ? CommunityGuildIdle : CommunityGuildLive;
            var target = active ? CommunityGuildLive : CommunityGuildIdle;
            source.Children.Remove(CommunityGuildSettings);
            target.Children.Add(CommunityGuildSettings);
            UpdateStartButtonState();
        }

        CommunityGuildCard.Visibility = Shown(active);
        CommunityGuildInviteCard.Visibility = Shown(!active && !IsHelping());
        CommunityGuildStart.IsEnabled = CanStartGuild();
        var count = communityGuild.Workers;
        var workersLabel = count == 1 ? "1 worker" : $"{count} workers";
        CommunityGuildSummary.Text = $"{workersLabel} · {guildDraft.Summary()}";
        CommunityGuildError.Title = "Unable to volunteer";
        CommunityGuildError.Message = status.Error ?? "Try again later.";
        CommunityGuildError.IsOpen = status.State == "error";
        CommunityGuildError.Visibility = Shown(CommunityGuildError.IsOpen);

        CommunityGuildSchedule.Visibility = Shown(guildDraft.Enabled);
        CommunityGuildValidation.Foreground = Palette.Danger;
        CommunityGuildValidation.Text = active
            ? "Select at least one day. The previous schedule is still in use."
            : "Select at least one day.";
        CommunityGuildValidation.Visibility = Shown(!guildDraft.IsValid);
        var start = VolunteerSchedule.ToTimeSpan(guildDraft.Start);
        var end = VolunteerSchedule.ToTimeSpan(guildDraft.End);
        CommunityGuildWindow.Text = start == end ? "All day" : "Overnight — ends next day";
        CommunityGuildWindow.Visibility = Shown(start >= end);

        CommunityGuildProgress.IsIndeterminate = status.State == "working";
        CommunityGuildProgress.Visibility = Shown(CommunityGuildProgress.IsIndeterminate);
        if (!active) return;
        CommunityGuildState.Text = $"{status.Description} · {workersLabel}";
        CommunityGuildRate.Text = status.Rate.ToString("N1");
        CommunityGuildTested.Text = status.Tested.ToString("N0");
        CommunityGuildVolunteers.Text = status.Volunteers.ToString("N0");
        CommunityStatus.Text = $"Seed Guild · {status.Description}";
    }
}
