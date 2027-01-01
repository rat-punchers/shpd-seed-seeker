// SPDX-License-Identifier: GPL-3.0-or-later
using System.Text;
using System.Text.Json;
using Xunit;

namespace SeedSeeker.Tests;

public sealed class GuildVolunteerTests
{
    [Fact]
    public void VolunteerScheduleValidatesCanonicalizesAndSummarizes()
    {
        var raw = new VolunteerSchedule(true, ["fri", "mon", "fri"], "22:00", "06:00");
        Assert.True(raw.IsValid);
        var clean = raw.Canonicalized();
        Assert.Equal(["mon", "fri"], clean.Days);
        Assert.Equal("Mon, Fri · 22:00–06:00 (+1d)", clean.Summary());

        var weekdays = new VolunteerSchedule(true, [.. VolunteerSchedule.Weekdays], "09:00", "17:00");
        Assert.Equal("Weekdays · 09:00–17:00", weekdays.Summary());

        var allDay = new VolunteerSchedule(true, [.. VolunteerSchedule.Weekends], "00:00", "00:00");
        Assert.Equal("Weekends · All day", allDay.Summary());

        Assert.Equal("Always on", VolunteerSchedule.Default.Summary());

        var emptyEnabled = new VolunteerSchedule(true, [], "22:00", "06:00");
        Assert.False(emptyEnabled.IsValid);
        Assert.False(new VolunteerSchedule(true, ["mon"], "25:00", "06:00").IsValid);
    }

    [Fact]
    public void GuildSettingsPersistsScheduleAndWorkers()
    {
        var dir = Path.Combine(Path.GetTempPath(), $"seed-seeker-guild-test-{Guid.NewGuid():N}");
        var path = Path.Combine(dir, "volunteer-schedule.json");
        try
        {
            var custom = new VolunteerSchedule(true, ["tue", "thu"], "23:30", "07:15");
            new GuildSettings(custom, 3).Save(path);
            var loaded = GuildSettings.Load(path);
            Assert.Equal(3, loaded.Workers);
            Assert.True(loaded.Schedule.Enabled);
            Assert.Equal(["tue", "thu"], loaded.Schedule.Days);
            Assert.Equal("23:30", loaded.Schedule.Start);
            Assert.Equal("07:15", loaded.Schedule.End);
        }
        finally
        {
            if (Directory.Exists(dir)) Directory.Delete(dir, recursive: true);
        }
    }

    [Fact]
    public void GuildVolunteerStartsConfiguresLivePollsAndStops()
    {
        var sentTypes = new List<string?>();
        var currentState = "idle";
        string? nextWindow = null;

        byte[] Respond(byte[] request)
        {
            using var doc = JsonDocument.Parse(request);
            var type = doc.RootElement.GetProperty("type").GetString();
            sentTypes.Add(type);
            switch (type)
            {
                case "guildStart":
                    currentState = "scheduled";
                    nextWindow = "Mon 22:00";
                    break;
                case "guildConfigure":
                    if (doc.RootElement.TryGetProperty("schedule", out var sched) &&
                        !sched.GetProperty("enabled").GetBoolean())
                    {
                        currentState = "connecting";
                        nextWindow = null;
                    }
                    break;
                case "guildStop":
                    currentState = "idle";
                    nextWindow = null;
                    break;
            }
            var payload = JsonSerializer.Serialize(new
            {
                state = currentState,
                origin = "https://seedseeker.nerdcoder.xyz",
                workers = 2,
                volunteers = 5,
                searches = 1,
                tested = 12_000UL,
                packets = 3UL,
                rate = currentState == "working" ? 420.5 : 0.0,
                schedule = VolunteerSchedule.Default,
                nextWindow,
                error = (string?)null,
            });
            return Encoding.UTF8.GetBytes(payload);
        }

        using var volunteer = new GuildVolunteer(8, Respond);
        volunteer.SetWorkers(2);
        volunteer.SetSchedule(new VolunteerSchedule(true, ["mon"], "22:00", "06:00"));
        volunteer.Start("https://seedseeker.nerdcoder.xyz");

        Assert.Equal("scheduled", volunteer.Status.State);
        Assert.True(volunteer.Status.IsActive);
        Assert.Equal("Paused · resumes Mon 22:00", volunteer.Status.Description);

        // Live reconfigure while active sends guildConfigure.
        volunteer.SetWorkers(4);
        volunteer.SetSchedule(VolunteerSchedule.Default);
        Assert.Equal("connecting", volunteer.Status.State);
        Assert.Contains("guildConfigure", sentTypes);

        volunteer.Stop();
        Assert.Equal("idle", volunteer.Status.State);
        Assert.False(volunteer.Status.IsActive);
    }
}
