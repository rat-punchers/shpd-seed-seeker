// SPDX-License-Identifier: GPL-3.0-or-later

namespace SeedSeeker;

internal sealed record ClusterSnapshot(
    string State, string Name, int Workers, int Capacity, int Active,
    ulong Tested, ulong Matches, double Rate, string? Error)
{
    public bool CanJoin => State is "idle" or "error";

    public string Description => State switch
    {
        "idle" => "Disconnected",
        "connecting" => "Connecting…",
        "ready" => "Ready for searches",
        "searching" => "Searching",
        "disabled" => "Disabled by controller",
        "reconnecting" => "Reconnecting…",
        _ => "Unable to help",
    };
}

/// <summary>One Environments dialog owns the process-wide helper. The Rust
/// engine handles all network activity, including reconnects and credentials.</summary>
internal sealed class ClusterHelper : IDisposable
{
    private readonly ClusterCommand command;
    private bool disposed;

    public const int NameLimit = 40;
    public int WorkerLimit { get; }
    public ClusterSnapshot Status { get; private set; }

    public ClusterHelper() : this(NativeEngine.AvailableWorkers, ClusterCommand.NativeCommand) { }

    internal ClusterHelper(int availableWorkers, Func<byte[], byte[]?> command)
    {
        this.command = new(command);
        WorkerLimit = Math.Clamp(availableWorkers, 1, 1024);
        Status = ReadStatus();
    }

    public static string? Destination(string link) => ClusterCommand.Destination(link, "/join#join=");

    public static bool ValidName(string name) =>
        name.Trim() is { Length: > 0 and <= NameLimit } trimmed && !trimmed.Any(char.IsControl);

    public void Join(string link, string name, int capacity)
    {
        link = link.Trim();
        if (disposed || !Status.CanJoin || Destination(link) is null || !ValidName(name)
            || capacity < 1 || capacity > WorkerLimit) return;
        Status = Send(new { type = "join", link, name = name.Trim(), capacity }) ?? DisconnectOnFailure();
    }

    public void Poll()
    {
        if (!disposed && !Status.CanJoin) Status = ReadStatus();
    }

    public void Stop()
    {
        if (!disposed && Status.State != "idle") Status = Leave() ?? Unavailable;
    }

    public void Dispose()
    {
        Stop();
        disposed = true;
    }

    private static readonly ClusterSnapshot Unavailable = new("error", "", 0, 0, 0, 0, 0, 0,
        "Could not read the helper status. Check that the app and engine are up to date.");

    private ClusterSnapshot ReadStatus() => Send(new { type = "status" }) ?? DisconnectOnFailure();
    private ClusterSnapshot? Leave() => Send(new { type = "leave" });

    private ClusterSnapshot DisconnectOnFailure()
    {
        // A join can have succeeded even if its response was unreadable.
        Leave();
        return Unavailable;
    }

    private ClusterSnapshot? Send(object request)
    {
        var snapshot = command.Read<ClusterSnapshot>(request);
        return snapshot?.State is "idle" or "error" or "connecting" or "ready" or "searching"
            or "disabled" or "reconnecting" ? snapshot : null;
    }
}
