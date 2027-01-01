// SPDX-License-Identifier: GPL-3.0-or-later
namespace SeedSeeker;

internal enum NetworkRole { Host, Connect, Help }

internal static class NetworkPresentation
{
    public static NetworkRole InitialRole(ControllerSnapshot host, ClusterSnapshot helper) =>
        !helper.CanJoin ? NetworkRole.Help : host.Active && !host.Hosting ? NetworkRole.Connect : NetworkRole.Host;

    public static string Helpers(IReadOnlyList<ClusterPeer> peers)
    {
        if (peers.Count == 0) return "No helpers connected";
        var available = peers.Where(p => p.Online && p.Enabled).ToList();
        var workers = available.Sum(p => p.Workers);
        return $"{available.Count} of {peers.Count} ready · {workers:N0} worker{(workers == 1 ? "" : "s")}";
    }

    public static (string Heading, string Note) Address(string origin, bool hosting)
    {
        if (Uri.TryCreate(origin, UriKind.Absolute, out var uri) && uri.IsLoopback)
            return ("Only on this PC", "This address accepts connections from this PC only. To share with other devices, host on a private network address.");
        return hosting
            ? ("Hosting on your private network", "Helpers on your LAN or Tailnet can discover this PC or join using this address.")
            : ("Cluster host", "Helpers on your private network can join using this address.");
    }

    public static int Half(int limit) => Math.Max(1, limit / 2);

    public static string? DeviceWarning(string name, bool validWorkers) =>
        !ClusterHelper.ValidName(name) ? "Enter a device name of 1 to 40 characters."
        : !validWorkers ? "Choose a whole number of CPU workers within this PC’s limit." : null;

    // Neither link tokens nor room identifiers should be discoverable by search.
    public static IReadOnlyList<PublicSearchListing> Filter(IReadOnlyList<PublicSearchListing> listings,
        string text, bool searchingOnly)
    {
        var words = text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
        if (!searchingOnly && words.Length == 0) return listings;
        return listings.Where(item => (!searchingOnly || item.Searching)
            && words.All(word => item.Title.Contains(word, StringComparison.OrdinalIgnoreCase))).ToList();
    }
}
