// SPDX-License-Identifier: GPL-3.0-or-later
using System.Text;
using System.Text.Json;
using Xunit;

namespace SeedSeeker.Tests;

public sealed class ClusterHostTests
{
    private const string HostOrigin = "http://192.168.1.20:46003";

    private static byte[] Snapshot(
        string state, bool? hosting = null, bool searching = false, bool waiting = false,
        string? origin = HostOrigin, string? error = null, int onlinePeers = 0)
    {
        var peers = Enumerable.Range(0, onlinePeers).Select(i => new
        {
            id = $"node-{i}", kind = "native", name = $"Node {i}", workers = 2, capacity = 4,
            enabled = true, online = true, active = searching ? 1 : 0, tested = 0UL, matches = 0UL,
            rate = 0.0, error = (string?)null,
        }).ToArray();

        if (hosting is bool value)
        {
            return JsonSerializer.SerializeToUtf8Bytes(new
            {
                state, hosting = value, origin, error, local = true, searching, waiting,
                tested = 0UL, matches = 0UL, rate = 0.0,
                localTested = 0UL, localMatches = 0UL, localRate = 0.0,
                peers,
            });
        }

        return JsonSerializer.SerializeToUtf8Bytes(new
        {
            state, origin, error, local = true, searching, waiting,
            tested = 0UL, matches = 0UL, rate = 0.0,
            localTested = 0UL, localMatches = 0UL, localRate = 0.0,
            peers,
        });
    }

    [Fact]
    public void DecodesHostingFlagWhenPresentOrOmittedAndFormatsDescriptions()
    {
        var replies = new Queue<byte[]>([
            Snapshot("online"),
            Snapshot("online", hosting: false),
            Snapshot("connecting", hosting: true),
            Snapshot("online", hosting: true, onlinePeers: 1),
            Snapshot("online", hosting: true, searching: true, onlinePeers: 2),
            Snapshot("online", hosting: true, searching: true, waiting: true),
        ]);
        var controller = new ClusterController(_ => replies.Dequeue());

        controller.Poll();
        Assert.False(controller.Status.Hosting);
        Assert.Equal("Controller connected", controller.Status.Description);
        Assert.Equal("Cluster ready · 0 helpers", controller.Status.FinderLabel);

        controller.Poll();
        Assert.False(controller.Status.Hosting);
        Assert.Equal("Controller connected", controller.Status.Description);

        controller.Poll();
        Assert.True(controller.Status.Hosting);
        Assert.Equal("Starting host…", controller.Status.Description);

        controller.Poll();
        Assert.True(controller.Status.Hosting);
        Assert.Equal("Hosting cluster", controller.Status.Description);
        Assert.Equal("Hosting cluster · 1 helper", controller.Status.FinderLabel);

        controller.Poll();
        Assert.Equal("Hosting · Distributed search", controller.Status.Description);
        Assert.Equal("Distributed search · 2 helpers", controller.Status.FinderLabel);

        controller.Poll();
        Assert.Equal("Hosting · Waiting for workers", controller.Status.Description);
        Assert.Equal("Hosting · Waiting for workers", controller.Status.FinderLabel);

        var mixedPeers = controller.Status with
        {
            Waiting = false,
            Searching = false,
            Peers =
            [
                new ClusterPeer("a", "native", "Desk", 2, 4, false, true, 0, 0, 0, 0, null),
                new ClusterPeer("b", "native", "Phone", 2, 4, true, true, 0, 0, 0, 0, null),
                new ClusterPeer("c", "native", "Offline", 2, 4, true, false, 0, 0, 0, 0, null),
            ],
        };
        Assert.Equal("Hosting cluster · 2 helpers", mixedPeers.FinderLabel);
    }

    [Fact]
    public void SuggestHostParsesValidReplyWithoutMutatingControllerState()
    {
        var requests = new List<string>();
        var controller = new ClusterController(request =>
        {
            requests.Add(Encoding.UTF8.GetString(request));
            return """{"host":" 192.168.1.20 ","port":46003}"""u8.ToArray();
        });
        var changes = 0;
        controller.Changed += () => changes++;

        var suggestion = controller.SuggestHost();

        Assert.Equal(new HostSuggestion("192.168.1.20", 46003), suggestion);
        Assert.Equal(["""{"type":"suggestHost"}"""], requests);
        Assert.Equal("idle", controller.Status.State);
        Assert.Equal(0, changes);
    }

    [Theory]
    [InlineData(null)]
    [InlineData("not json")]
    [InlineData("""{"host":"","port":46003}""")]
    [InlineData("""{"host":"192.168.1.20","port":0}""")]
    [InlineData("""{"host":"192.168.1.20","port":65536}""")]
    public void SuggestHostFallsBackOnFailureOrInvalidPayload(string? payload)
    {
        var controller = new ClusterController(_ => payload is null ? null : Encoding.UTF8.GetBytes(payload));
        Assert.Equal(HostSuggestion.Fallback, controller.SuggestHost());
        Assert.Equal(new HostSuggestion("0.0.0.0", 46003), HostSuggestion.Fallback);
    }

    [Fact]
    public void NativeBridgeSuggestHostReturnsValidSuggestion()
    {
        var suggestion = new ClusterController().SuggestHost();
        Assert.False(string.IsNullOrWhiteSpace(suggestion.Host));
        Assert.True(ClusterController.ValidPort(suggestion.Port));
    }

    [Fact]
    public void HostDefaultsBlankAddressToAllInterfacesAndIncludesDeviceName()
    {
        var requests = new List<string>();
        var controller = new ClusterController(request =>
        {
            requests.Add(Encoding.UTF8.GetString(request));
            return Snapshot("online", hosting: true, origin: HostOrigin);
        });
        var changes = 0;
        controller.Changed += () => changes++;

        controller.Host("192.168.1.20", 0);
        controller.Host("192.168.1.20", -1);
        controller.Host("192.168.1.20", 65536);
        Assert.Empty(requests);
        Assert.Equal(0, changes);

        controller.Host("   ", 46003, "  Desk  ");
        Assert.Equal(["""{"type":"host","host":"0.0.0.0","port":46003,"name":"Desk"}"""], requests);
        Assert.True(controller.Status.Online);
        Assert.True(controller.Status.Hosting);
        Assert.Equal(HostOrigin, controller.Status.Origin);
        Assert.Equal(1, changes);

        // Already active: further Host calls are ignored.
        controller.Host("127.0.0.1", 46004, "Other");
        Assert.Single(requests);
        Assert.Equal(1, changes);
    }

    [Fact]
    public void HostUsesDefaultDeviceNameWhenOmittedAndBlocksDuringLocalFind()
    {
        var requests = new List<string>();
        var controller = new ClusterController(request =>
        {
            requests.Add(Encoding.UTF8.GetString(request));
            return Snapshot("idle", hosting: false, origin: null);
        });

        using (controller.BeginFind())
        {
            controller.Host("192.168.1.20", 46003);
            Assert.Equal(["""{"type":"controller"}"""], requests);
        }

        controller.Host("  192.168.1.20  ", 46003);
        Assert.Equal(2, requests.Count);
        using var doc = JsonDocument.Parse(requests[1]);
        var root = doc.RootElement;
        Assert.Equal("host", root.GetProperty("type").GetString());
        Assert.Equal("192.168.1.20", root.GetProperty("host").GetString());
        Assert.Equal(46003, root.GetProperty("port").GetInt32());
        Assert.Equal(ClusterController.DefaultDeviceName(), root.GetProperty("name").GetString());
    }

    [Theory]
    [InlineData("46003", true, 46003)]
    [InlineData(" 1 ", true, 1)]
    [InlineData("65535", true, 65535)]
    [InlineData("0", false, 0)]
    [InlineData("-1", false, 0)]
    [InlineData("65536", false, 0)]
    [InlineData("+46003", false, 0)]
    [InlineData("abc", false, 0)]
    [InlineData("", false, 0)]
    [InlineData(null, false, 0)]
    public void TryParsePortAcceptsOnlyValidUnsignedPorts(string? input, bool expectedValid, int expectedPort)
    {
        var valid = ClusterController.TryParsePort(input, out var port);
        Assert.Equal(expectedValid, valid);
        if (expectedValid) Assert.Equal(expectedPort, port);
    }
}
