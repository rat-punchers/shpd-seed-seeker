// SPDX-License-Identifier: GPL-3.0-or-later
using System.Globalization;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace SeedSeeker;

/// <summary>
/// Recurring local-time window restricting when Seed Guild volunteering is allowed to run.
/// Wire shape matches Rust <c>shpd_seedfinder_cluster::VolunteerSchedule</c>.
/// </summary>
public sealed record VolunteerSchedule(
    [property: JsonPropertyName("enabled")] bool Enabled,
    [property: JsonPropertyName("days")] string[] Days,
    [property: JsonPropertyName("start")] string Start,
    [property: JsonPropertyName("end")] string End)
{
    public static readonly string[] AllDays = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    public static readonly string[] Weekdays = ["mon", "tue", "wed", "thu", "fri"];
    public static readonly string[] Weekends = ["sat", "sun"];

    public static VolunteerSchedule Default { get; } = new(false, [.. AllDays], "22:00", "06:00");

    public bool IsValid =>
        TryParseTime(Start, out _) &&
        TryParseTime(End, out _) &&
        Days is not null &&
        Days.All(d => AllDays.Contains(d?.ToLowerInvariant())) &&
        (!Enabled || Days.Length > 0);

    public VolunteerSchedule Canonicalized()
    {
        var seen = new HashSet<string>(StringComparer.Ordinal);
        if (Days is not null)
        {
            foreach (var day in Days)
            {
                var lower = day?.Trim().ToLowerInvariant();
                if (lower is not null && AllDays.Contains(lower)) seen.Add(lower);
            }
        }
        var ordered = AllDays.Where(seen.Contains).ToArray();
        var start = TryParseTime(Start, out var sMin) ? FormatMinutes(sMin) : Default.Start;
        var end = TryParseTime(End, out var eMin) ? FormatMinutes(eMin) : Default.End;
        return new(Enabled, ordered, start, end);
    }

    public string Summary()
    {
        if (!Enabled) return "Always on";
        var canonical = Canonicalized();
        if (canonical.Days.Length == 0) return "No days selected";
        var daysLabel = DescribeDays(canonical.Days);
        if (canonical.Start == canonical.End) return $"{daysLabel} · All day";
        var wraps = TryParseTime(canonical.Start, out var s) && TryParseTime(canonical.End, out var e) && s > e;
        var range = wraps ? $"{canonical.Start}–{canonical.End} (+1d)" : $"{canonical.Start}–{canonical.End}";
        return $"{daysLabel} · {range}";
    }

    public static bool TryParseTime(string? value, out int minutes)
    {
        minutes = 0;
        if (string.IsNullOrEmpty(value) || value.Length != 5 || value[2] != ':') return false;
        if (!int.TryParse(value[..2], NumberStyles.None, CultureInfo.InvariantCulture, out var hour)) return false;
        if (!int.TryParse(value[3..5], NumberStyles.None, CultureInfo.InvariantCulture, out var minute)) return false;
        if (hour is < 0 or > 23 || minute is < 0 or > 59) return false;
        minutes = hour * 60 + minute;
        return true;
    }

    public static string FormatMinutes(int minutes)
    {
        var clamped = Math.Clamp(minutes, 0, 23 * 60 + 59);
        return $"{clamped / 60:00}:{clamped % 60:00}";
    }

    public static TimeSpan ToTimeSpan(string value) =>
        TryParseTime(value, out var m) ? TimeSpan.FromMinutes(m) : TimeSpan.FromHours(22);

    public static string FromTimeSpan(TimeSpan span)
    {
        var total = ((int)Math.Floor(span.TotalMinutes) % (24 * 60) + 24 * 60) % (24 * 60);
        return FormatMinutes(total);
    }

    public static string DayShortLabel(string day) => day switch
    {
        "mon" => "Mon",
        "tue" => "Tue",
        "wed" => "Wed",
        "thu" => "Thu",
        "fri" => "Fri",
        "sat" => "Sat",
        "sun" => "Sun",
        _ => day,
    };

    private static string DescribeDays(string[] days)
    {
        if (days.SequenceEqual(AllDays)) return "Every day";
        if (days.SequenceEqual(Weekdays)) return "Weekdays";
        if (days.SequenceEqual(Weekends)) return "Weekends";
        return string.Join(", ", days.Select(DayShortLabel));
    }
}

/// <summary>Device-local persistence for Seed Guild worker count and schedule.</summary>
public sealed record GuildSettings(VolunteerSchedule Schedule, int? Workers = null)
{
    private sealed class Stored
    {
        [JsonPropertyName("schedule")] public VolunteerSchedule? Schedule { get; set; }
        [JsonPropertyName("workers")] public int? Workers { get; set; }
    }

    public static string DefaultPath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "Seed Seeker",
        "volunteer-schedule.json");

    public static GuildSettings Load(string path)
    {
        try
        {
            if (File.Exists(path) && JsonSerializer.Deserialize<Stored>(File.ReadAllText(path)) is { } saved)
            {
                var schedule = saved.Schedule is { } s && s.IsValid
                    ? s.Canonicalized()
                    : VolunteerSchedule.Default;
                return new(schedule, saved.Workers);
            }
        }
        catch { }
        return new(VolunteerSchedule.Default, null);
    }

    public void Save(string path)
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            var clean = Schedule.IsValid ? Schedule.Canonicalized() : VolunteerSchedule.Default;
            File.WriteAllText(path, JsonSerializer.Serialize(new Stored { Schedule = clean, Workers = Workers }));
        }
        catch { }
    }
}
