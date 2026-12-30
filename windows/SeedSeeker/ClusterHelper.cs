// SPDX-License-Identifier: GPL-3.0-or-later

namespace SeedSeeker;

internal sealed record DiscoveredHost(
    string Name, string Origin, string Source, int Peers, bool Compatible)
{
    public string SourceLabel => Source switch
    {
        "lan" => "LAN",
        "tailnet" => "Tailnet",
        _ => Source,
    };

    public string PeerSummary => Peers == 1 ? "1 helper" : $"{Peers} helpers";
}

internal sealed record DiscoveryResponse(DiscoveredHost[]? Hosts);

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
/// engine handles all network activity, including discovery and reconnects.</summary>
internal sealed class ClusterHelper : IDisposable
{
    private readonly ClusterCommand command;
    private bool disposed;
    private int discoveryGeneration;

    public const int NameLimit = 40;
    public int WorkerLimit { get; }
    public ClusterSnapshot Status { get; private set; }
    public IReadOnlyList<DiscoveredHost> DiscoveredHosts { get; private set; } = [];
    public bool Discovering { get; private set; }
    public string Address { get; set; } = "";
    public string DeviceName { get; set; } = ClusterController.DefaultDeviceName();
    public int Capacity { get; set; } = 1;

    public ClusterHelper() : this(NativeEngine.AvailableWorkers, ClusterCommand.NativeCommand) { }

    internal ClusterHelper(int availableWorkers, Func<byte[], byte[]?> command)
    {
        this.command = new(command);
        WorkerLimit = Math.Clamp(availableWorkers, 1, 1024);
        Status = ReadStatus();
    }

    public static string? Destination(string address) => ClusterCommand.JoinDestination(address);

    public static bool ValidName(string name) =>
        name.Trim() is { Length: > 0 and <= NameLimit } trimmed && !trimmed.Any(char.IsControl);

    public async Task<IReadOnlyList<DiscoveredHost>> DiscoverAsync(CancellationToken cancellationToken = default)
    {
        if (disposed || Discovering) return DiscoveredHosts;
        var generation = ++discoveryGeneration;
        Discovering = true;
        try
        {
            var response = await Task.Run(command.Discover, cancellationToken);
            if (disposed || generation != discoveryGeneration || cancellationToken.IsCancellationRequested)
                return DiscoveredHosts;
            DiscoveredHosts = (response?.Hosts ?? [])
                .Where(h => h is not null && !string.IsNullOrWhiteSpace(h.Name) &&
                            ClusterCommand.Origin(h.Origin) is not null &&
                            !string.IsNullOrWhiteSpace(h.Source) && h.Peers >= 0)
                .Select(h => h with
                {
                    Name = h.Name.Trim(),
                    Origin = ClusterCommand.Origin(h.Origin)!,
                    Source = h.Source.Trim(),
                })
                .ToArray();
            return DiscoveredHosts;
        }
        catch (OperationCanceledException)
        {
            return DiscoveredHosts;
        }
        finally
        {
            if (generation == discoveryGeneration) Discovering = false;
        }
    }

    public void Join(string? addressOverride = null) =>
        Join(addressOverride ?? Address, DeviceName, Capacity);

    public void Join(string address, string name, int capacity)
    {
        address = address.Trim();
        if (disposed || !Status.CanJoin || Destination(address) is null || !ValidName(name)
            || capacity < 1 || capacity > WorkerLimit) return;
        Status = Validate(command.Join(address, name.Trim(), capacity)) ?? DisconnectOnFailure();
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
        discoveryGeneration++;
        Discovering = false;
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

    private ClusterSnapshot? Send(object request) => Validate(command.Read<ClusterSnapshot>(request));

    private static ClusterSnapshot? Validate(ClusterSnapshot? snapshot) =>
        snapshot?.State is "idle" or "error" or "connecting" or "ready" or "searching"
            or "disabled" or "reconnecting" ? snapshot : null;
}
