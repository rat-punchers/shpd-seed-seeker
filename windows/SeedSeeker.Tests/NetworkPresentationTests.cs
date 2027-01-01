// SPDX-License-Identifier: GPL-3.0-or-later
using Xunit;

namespace SeedSeeker.Tests;

public sealed class NetworkPresentationTests
{
    private static readonly PublicSearchListing[] Listings =
    [
        new("hidden-room", "secret-token", "Ring of wealth", 2, false, 10),
        new("another-room", "credential", "Ring of Might", 0, true, 20),
    ];

    [Fact]
    public void LobbyFiltersPublicTitlesOnlyAndPreservesJoinTarget()
    {
        Assert.Same(Listings, NetworkPresentation.Filter(Listings, " ", false));
        Assert.Same(Listings[0], Assert.Single(NetworkPresentation.Filter(Listings, "  WEALTH  ring ", false)));
        Assert.Same(Listings[1], Assert.Single(NetworkPresentation.Filter(Listings, "ring", true)));
        Assert.Empty(NetworkPresentation.Filter(Listings, "secret-token", false));
        Assert.Empty(NetworkPresentation.Filter(Listings, "hidden-room", false));
    }

    [Theory]
    [InlineData(0, 0, false, "No public searches yet")]
    [InlineData(0, 0, true, "No public searches yet")]
    [InlineData(0, 3, true, "No matching searches")]
    [InlineData(1, 3, true, "1 of 3 shown")]
    [InlineData(3, 3, false, "3 available")]
    public void LobbyHasOneStatusWhetherEmptyOrFiltered(int shown, int total, bool filtering, string expected)
    {
        Assert.Equal(expected, NetworkPresentation.LobbySummary(shown, total, filtering, null));
        var time = new DateTime(2026, 6, 1, 9, 0, 0);
        Assert.Equal($"{expected} · Updated {time:t}", NetworkPresentation.LobbySummary(shown, total, filtering, time));
    }

    [Fact]
    public void RoleFollowsAnActiveSessionWhenReopening()
    {
        var host = ControllerSnapshot.Idle;
        var helper = new ClusterSnapshot("idle", "", 0, 0, 0, 0, 0, 0, null);
        Assert.Equal(NetworkRole.Host, NetworkPresentation.InitialRole(host, helper));
        Assert.Equal(NetworkRole.Connect, NetworkPresentation.InitialRole(host with { State = "online" }, helper));
        Assert.Equal(NetworkRole.Host, NetworkPresentation.InitialRole(host with { State = "online", Hosting = true }, helper));
        Assert.Equal(NetworkRole.Help, NetworkPresentation.InitialRole(host, helper with { State = "reconnecting" }));
    }

    [Theory]
    [InlineData("http://127.0.0.1:46003", true)]
    [InlineData("http://127.0.0.2:1234", true)]
    [InlineData("http://localhost:1234", false)]
    public void LoopbackDoesNotPromiseRemoteConnections(string origin, bool hosting)
    {
        var address = NetworkPresentation.Address(origin, hosting);
        Assert.Equal("Only on this PC", address.Heading);
        Assert.DoesNotContain("LAN", address.Note);
        Assert.Contains("LAN", NetworkPresentation.Address("http://192.168.1.1:46003", true).Note);
        Assert.Equal("Cluster host", NetworkPresentation.Address("http://10.0.0.1", false).Heading);
    }

    [Fact]
    public void DeviceStatusCountsOnlyEnabledOnlineWorkers()
    {
        var peer = new ClusterPeer("a", "native", "PC", 3, 5, true, true, 2, 0, 0, 0, null);
        Assert.Equal("No helpers connected", NetworkPresentation.Helpers([]));
        Assert.Equal("1 of 3 ready · 3 workers", NetworkPresentation.Helpers(
            [peer, peer with { Online = false }, peer with { Enabled = false }]));
        Assert.Equal(1, NetworkPresentation.Half(1));
        Assert.Equal(3, NetworkPresentation.Half(7));
        Assert.NotNull(NetworkPresentation.DeviceWarning("  ", true));
        Assert.NotNull(NetworkPresentation.DeviceWarning("PC", false));
        Assert.Null(NetworkPresentation.DeviceWarning("PC", true));
    }

    [Fact]
    public void CatalogSearchPreservesTheDraftAndHonorsBlanketRestrictions()
    {
        var query = new QuerySettings();
        var sheet = RequirementSheet.Open(query, null, offerResin: true);
        var initial = sheet.Form;
        var options = RequirementSuggestion.Options(sheet);
        Assert.Empty(RequirementSuggestion.Filter(options, "   "));
        var ring = Assert.Single(RequirementSuggestion.Filter(options, " wealth   RING"));
        Assert.Same(initial, sheet.Form);
        Assert.Equal("ring_wealth", ring.Select(sheet).Form.Item.Value);
        Assert.Equal("weapon", sheet.Form.Kind.Value);
        Assert.Contains(options, option => option.Item == "arcane_resin");
        var blanket = RequirementSheet.Open(query, null, blanket: true, offerResin: true);
        Assert.DoesNotContain(RequirementSuggestion.Options(blanket), option => option.Item == "arcane_resin");
        Assert.Empty(query.Requirements);
    }
}
