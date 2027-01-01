// SPDX-License-Identifier: GPL-3.0-or-later

namespace SeedSeeker;

/// <summary>
/// Live snapshot returned by Rust <c>shpd_seedfinder_cluster::guild</c>.
/// Intentionally omits any match count because pool packets include hidden canary checks.
/// </summary>
internal sealed record GuildSnapshot(
    string State,
    string Origin,
    int Workers,
    int Volunteers,
    int Searches,
    ulong Tested,
    ulong Packets,
    double Rate,
    VolunteerSchedule? Schedule,
    string? NextWindow,
    string? Error)
{
    public bool IsActive => State is not ("idle" or "error");

    public string Description => State switch
    {
        "idle" => "Idle",
        "scheduled" => NextWindow is { Length: > 0 } w ? $"Paused · resumes {w}" : "Paused outside schedule",
        "connecting" => "Connecting…",
        "standby" => "Standing by",
        "working" => "Boosting searches",
        "reconnecting" => "Reconnecting…",
        _ => "Unable to volunteer",
    };

    public static GuildSnapshot Idle(VolunteerSchedule schedule) =>
        new("idle", "", 0, 0, 0, 0, 0, 0, schedule, null, null);
}

/// <summary>
/// Process-wide Seed Guild pool volunteer wrapper with recurring schedule and live reconfigure.
/// </summary>
internal sealed class GuildVolunteer : IDisposable
{
    private readonly ClusterCommand command;
    private readonly string? settingsPath;
    private bool disposed;

    public int WorkerLimit { get; }
    public int Workers { get; private set; }
    public VolunteerSchedule Schedule { get; private set; }
    public GuildSnapshot Status { get; private set; }

    public bool CanStart =>
        !disposed && !Status.IsActive && Schedule.IsValid && Workers >= 1 && Workers <= WorkerLimit;

    public GuildVolunteer()
        : this(NativeEngine.AvailableWorkers, ClusterCommand.NativeCommand, GuildSettings.DefaultPath) { }

    internal GuildVolunteer(int availableWorkers, Func<byte[], byte[]?> command, string? settingsPath = null)
    {
        this.command = new(command);
        this.settingsPath = settingsPath;
        WorkerLimit = Math.Clamp(availableWorkers, 1, 1024);
        var saved = settingsPath is not null ? GuildSettings.Load(settingsPath) : new GuildSettings(VolunteerSchedule.Default);
        Schedule = saved.Schedule;
        var defaultWorkers = Math.Clamp(WorkerLimit / 2, 1, WorkerLimit);
        Workers = Math.Clamp(saved.Workers ?? defaultWorkers, 1, WorkerLimit);
        Status = ReadStatus() ?? GuildSnapshot.Idle(Schedule);
    }

    public void SetWorkers(int count)
    {
        var clamped = Math.Clamp(count, 1, WorkerLimit);
        if (clamped == Workers) return;
        Workers = clamped;
        SaveSettings();
        if (!disposed && Status.IsActive)
        {
            Status = Validate(command.GuildConfigure(workers: clamped)) ?? StopOnFailure();
        }
    }

    public void SetSchedule(VolunteerSchedule next)
    {
        Schedule = next;
        if (!next.IsValid) return;
        var clean = next.Canonicalized();
        Schedule = clean;
        SaveSettings();
        if (!disposed && Status.IsActive)
        {
            Status = Validate(command.GuildConfigure(schedule: clean)) ?? StopOnFailure();
        }
    }

    public void Start(string? origin = null)
    {
        if (!CanStart) return;
        var clean = Schedule.Canonicalized();
        Schedule = clean;
        SaveSettings();
        var trimmedOrigin = string.IsNullOrWhiteSpace(origin) ? null : origin.Trim();
        Status = Validate(command.GuildStart(trimmedOrigin, Workers, clean)) ?? StopOnFailure();
    }

    public void Poll()
    {
        if (!disposed && Status.IsActive)
        {
            Status = ReadStatus() ?? StopOnFailure();
        }
    }

    public void Stop()
    {
        if (disposed || Status.State == "idle") return;
        Status = Validate(command.GuildStop()) ?? Unavailable(Schedule);
    }

    public void ClearError()
    {
        if (!disposed && Status.State == "error") Status = GuildSnapshot.Idle(Schedule);
    }

    public void Dispose()
    {
        if (disposed) return;
        Stop();
        disposed = true;
    }

    private void SaveSettings()
    {
        if (settingsPath is not null) new GuildSettings(Schedule, Workers).Save(settingsPath);
    }

    private GuildSnapshot? ReadStatus() => Validate(command.GuildStatus());

    private GuildSnapshot StopOnFailure()
    {
        command.GuildStop();
        return Unavailable(Schedule);
    }

    private static GuildSnapshot Unavailable(VolunteerSchedule schedule) =>
        new("error", "", 0, 0, 0, 0, 0, 0, schedule, null,
            "Could not read Seed Guild status. Check that the app and engine are up to date.");

    private static GuildSnapshot? Validate(GuildSnapshot? snapshot) =>
        snapshot?.State is "idle" or "scheduled" or "connecting" or "standby"
            or "working" or "reconnecting" or "error" ? snapshot : null;
}
