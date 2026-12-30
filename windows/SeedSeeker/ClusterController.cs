// SPDX-License-Identifier: GPL-3.0-or-later
using System.Globalization;

namespace SeedSeeker;

internal sealed record HostSuggestion(string Host, int Port)
{
    public const string DefaultHost = "0.0.0.0";
    public const int DefaultPort = 46003;
    public static readonly HostSuggestion Fallback = new(DefaultHost, DefaultPort);
}

internal sealed record ClusterPeer(
    string Id, string Kind, string Name, int Workers, int Capacity, bool Enabled, bool Online,
    int Active, ulong Tested, ulong Matches, double Rate, string? Error);

internal sealed record ControllerSnapshot(
    string State, string? Origin, string? Error, bool Local, bool Searching, bool Waiting,
    ulong Tested, ulong Matches, double Rate, ulong LocalTested, ulong LocalMatches, double LocalRate,
    ClusterPeer[] Peers, bool Hosting = false)
{
    public static readonly ControllerSnapshot Idle = new("idle", null, null, true, false, false,
        0, 0, 0, 0, 0, 0, []);

    public bool Active => State is "connecting" or "online" or "reconnecting";
    public bool Online => State == "online";

    public string Description => State switch
    {
        "connecting" => Hosting ? "Starting host…" : "Connecting…",
        "reconnecting" => "Reconnecting…",
        "error" => "Controller disconnected",
        "online" when Waiting => Hosting ? "Hosting · Waiting for workers" : "Waiting for workers",
        "online" when Searching => Hosting ? "Hosting · Distributed search" : "Distributed search",
        "online" => Hosting ? "Hosting cluster" : "Controller connected",
        _ => "Disconnected",
    };

    public string FinderLabel
    {
        get
        {
            if (!Online || Waiting) return Description;
            var count = Peers.Count(p => p.Online);
            var prefix = Searching ? "Distributed search" : Hosting ? "Hosting cluster" : "Cluster ready";
            return $"{prefix} · {count} {(count == 1 ? "helper" : "helpers")}";
        }
    }
}

/// <summary>Window-owned controller. Native start and resume route through the
/// connected controller automatically. Polls also update Find with the panel closed.</summary>
internal sealed class ClusterController
{
    public const string DefaultHostAddress = HostSuggestion.DefaultHost;

    private readonly ClusterCommand command;
    public ControllerSnapshot Status { get; private set; } = ControllerSnapshot.Idle;
    public FindRun? Find { get; private set; }
    public bool CanConnect => !Status.Active && Find is null;
    public event Action? Changed;

    public ClusterController() : this(ClusterCommand.NativeCommand) { }
    internal ClusterController(Func<byte[], byte[]?> send) => command = new(send);

    public static string? Destination(string link) => ClusterCommand.HostLink(link);
    public static bool ValidPort(int port) => port is >= 1 and <= 65535;
    public static bool TryParsePort(string? text, out int port) =>
        int.TryParse(text?.Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out port) && ValidPort(port);

    public static string DefaultDeviceName()
    {
        var machine = Environment.MachineName?.Trim();
        return !string.IsNullOrEmpty(machine) && ClusterHelper.ValidName(machine) ? machine : "Windows PC";
    }

    public HostSuggestion SuggestHost()
    {
        var suggestion = command.Read<HostSuggestion>(new { type = "suggestHost" });
        return suggestion is not null && !string.IsNullOrWhiteSpace(suggestion.Host) && ValidPort(suggestion.Port)
            ? suggestion with { Host = suggestion.Host.Trim() }
            : HostSuggestion.Fallback;
    }

    public void Poll() => Send(new { type = "controller" });

    public FindRun BeginFind()
    {
        if (Find is not null) throw new InvalidOperationException("A search is already running.");
        // Capture what Find showed before polling. If the controller stopped
        // between ticks, cancel this click instead of silently starting locally.
        Find = new FindRun(this);
        Poll();
        return Find;
    }

    internal void EndFind(FindRun run)
    {
        if (Find != run) return;
        Find = null;
        Changed?.Invoke();
    }

    // Worker-side preflight. Only UI-thread Poll publishes a new snapshot.
    internal ControllerSnapshot? ReadStatus() => Validate(command.Read<ControllerSnapshot>(new { type = "controller" }));

    public void Host(string? host = null, int port = HostSuggestion.DefaultPort, string? name = null)
    {
        if (!CanConnect || !ValidPort(port)) return;
        var bind = string.IsNullOrWhiteSpace(host) ? DefaultHostAddress : host.Trim();
        var hostName = !string.IsNullOrWhiteSpace(name) && ClusterHelper.ValidName(name)
            ? name.Trim()
            : DefaultDeviceName();
        Apply(command.Host(bind, port, hostName));
    }

    public void Connect(string link)
    {
        link = link.Trim();
        if (CanConnect && Destination(link) is not null) Send(new { type = "control", link });
    }

    public void Disconnect()
    {
        if (Find is { Distributed: true } run) run.Cancel();
        if (Status.State != "idle") Send(new { type = "disconnect" });
    }

    public void SetLocal(bool enabled)
    {
        if (Status.Active && Status.Local != enabled) Send(new { type = "local", enabled });
    }

    public void Configure(string id, string name, int workers, bool enabled)
    {
        var peer = Status.Peers.FirstOrDefault(p => p.Id == id);
        if (!Status.Online || peer is null || !ClusterHelper.ValidName(name) ||
            workers < 1 || workers > peer.Capacity) return;
        Send(new { type = "configure", id, name = name.Trim(), workers, enabled });
    }

    public void Forget(string id)
    {
        if (Status.Online && Status.Peers.Any(p => p.Id == id)) Send(new { type = "forget", id });
    }

    private static ControllerSnapshot? Validate(ControllerSnapshot? next)
    {
        if (next?.State is not ("idle" or "connecting" or "online" or "reconnecting" or "error") ||
            next.Peers is null || next.Peers.Any(p => p is null || string.IsNullOrEmpty(p.Id) ||
                p.Capacity is < 1 or > 1024 || p.Workers < 1 || p.Workers > p.Capacity))
        {
            return null;
        }
        return next with { Origin = ClusterCommand.Origin(next.Origin) };
    }

    private void Send(object request) => Apply(command.Read<ControllerSnapshot>(request));

    private void Apply(ControllerSnapshot? raw)
    {
        var next = Validate(raw);
        if (next is null)
        {
            // A control request may have succeeded even if we lost its reply.
            command.Read<ControllerSnapshot>(new { type = "disconnect" });
            Status = ControllerSnapshot.Idle with
            {
                State = "error", Error = "Could not read controller status. Check that the app and engine are up to date.",
            };
        }
        else
        {
            Status = next;
        }
        if (Find is { } run && !run.Matches(Status)) run.Cancel();
        Changed?.Invoke();
    }
}
