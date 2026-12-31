// SPDX-License-Identifier: GPL-3.0-or-later
using System.Text.Json;
using Xunit;

namespace SeedSeeker.Tests;

public sealed class ClusterControllerTests
{
    private const string Origin = "http://127.0.0.1:46003";
    private const string HostToken = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    private const string JoinToken = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    private const string Link = Origin + "/#host=" + HostToken;
    private const string JoinFragment = Origin + "/join#join=" + JoinToken;

    private static byte[] Snapshot(string state, bool searching = false, bool waiting = false,
        bool local = true, string? error = null, string origin = Origin) =>
        JsonSerializer.SerializeToUtf8Bytes(new
        {
            state, origin, error, local, searching, waiting,
            tested = ulong.MaxValue, matches = 5_000_000_000UL, rate = 420.5,
            localTested = 500, localMatches = 1, localRate = 120.5,
            peers = new[]
            {
                new { id = "node-a", kind = "native", name = "Desk", workers = 2, capacity = 4, enabled = true,
                    online = true, active = 1, tested = 7_000_000_000UL, matches = 2, rate = 300.0, error = (string?)null },
                new { id = "node-b", kind = "browser", name = "Tab", workers = 1, capacity = 2, enabled = false,
                    online = false, active = 0, tested = 0UL, matches = 0, rate = 0.0, error = (string?)"Try again" },
            },
        });

    [Fact]
    public void PreviewsOnlyTheOriginOfAnExternalControllerLink()
    {
        Assert.Equal(Origin, ClusterController.Destination(Link));
        Assert.Equal("https://host.test", ClusterController.Destination($"https://host.test/#host={HostToken}"));
        Assert.Equal("https://host.test", ClusterController.Destination($"https://host.test/?room=AbCdEfGhIjKlMnOpQrStUvWx#host={HostToken}"));
        Assert.Null(ClusterController.Destination($"https://host.test/?room=short#host={HostToken}"));
        Assert.Null(ClusterController.Destination(JoinFragment));
        Assert.Null(ClusterController.Destination(Origin + "/#host="));
        Assert.Null(ClusterController.Destination(Origin + "/#host=short"));
        Assert.Null(ClusterController.Destination(Origin + $"//#host={HostToken}"));
        Assert.Null(ClusterController.Destination(Origin + $"/#host={HostToken}#join={JoinToken}"));
        Assert.Null(ClusterController.Destination($"https://name:password@host.test/#host={HostToken}"));
        Assert.Null(ClusterController.Destination($"https://host.test/path/#host={HostToken}"));
        Assert.Null(ClusterController.Destination($"https://host.test/?token=secret/#host={HostToken}"));
        Assert.Null(ClusterController.Destination($"http://localhost:46003/#host={HostToken}"));
        Assert.Null(ClusterController.Destination($"http://8.8.8.8:46003/#host={HostToken}"));
        Assert.Null(ClusterController.Destination($"file:///tmp/#host={HostToken}"));
        Assert.Null(ClusterController.Destination("not a link"));
    }

    [Fact]
    public void ControllerSendsCredentialsOnceAndPublishesLiveFindStatus()
    {
        var calls = new List<string>();
        byte[]? credential = null;
        var controller = new ClusterController(request =>
        {
            using var doc = JsonDocument.Parse(request);
            var root = doc.RootElement;
            var type = root.GetProperty("type").GetString()!;
            calls.Add(type);
            if (type == "control")
            {
                credential = request;
                Assert.Equal(Link, root.GetProperty("link").GetString());
                return Snapshot("connecting");
            }
            Assert.Single(root.EnumerateObject());
            return calls.Count switch
            {
                1 or 6 => Snapshot("idle"),
                3 => Snapshot("online", searching: true),
                4 => Snapshot("reconnecting", searching: true),
                _ => Snapshot("online", searching: true, waiting: true),
            };
        });
        var changes = 0;
        controller.Changed += () => changes++;
        controller.Poll();
        Assert.False(controller.Status.Active);
        controller.Connect(JoinFragment);
        controller.Connect($"  {Link}  ");
        Assert.All(Assert.IsType<byte[]>(credential), b => Assert.Equal(0, b));
        Assert.True(controller.Status.Active);
        controller.Connect(Link);
        controller.Poll();
        var status = controller.Status;
        Assert.Equal("Distributed search · 1 helper", status.FinderLabel);
        Assert.Equal(ulong.MaxValue, status.Tested);
        Assert.Equal(5_000_000_000UL, status.Matches);
        Assert.Equal(420.5, status.Rate);
        Assert.Equal((500UL, 1UL, 120.5), (status.LocalTested, status.LocalMatches, status.LocalRate));
        Assert.Equal(new ClusterPeer("node-a", "native", "Desk", 2, 4, true, true, 1, 7_000_000_000, 2, 300, null),
            status.Peers[0]);
        Assert.Equal("Try again", status.Peers[1].Error);
        controller.Poll();
        Assert.True(controller.Status.Active);
        Assert.False(controller.Status.Online);
        controller.Connect(Link);
        controller.Poll();
        Assert.Equal("Waiting for workers", controller.Status.FinderLabel);
        controller.Disconnect();
        Assert.False(controller.Status.Active);
        Assert.Equal(["controller", "control", "controller", "controller", "controller", "disconnect"], calls);
        Assert.Equal(calls.Count, changes);
    }

    [Fact]
    public void SendsAllSettingsForOfflineHelpersAndEnforcesTheirLimits()
    {
        var requests = new List<string>();
        var controller = new ClusterController(request =>
        {
            requests.Add(System.Text.Encoding.UTF8.GetString(request));
            return Snapshot("online", local: requests.Count == 1);
        });
        controller.Poll();
        controller.SetLocal(false);
        Assert.False(controller.Status.Local);
        controller.SetLocal(false);
        controller.Configure("node-b", "", 1, true);
        controller.Configure("node-b", new string('a', 41), 1, true);
        controller.Configure("node-b", "Desk", 0, true);
        controller.Configure("node-b", "Desk", 3, true);
        controller.Configure("unknown", "Desk", 1, true);
        controller.Forget("unknown");
        controller.Configure("node-b", "  Office  ", 2, true);
        controller.Configure("node-a", "Desk", 1, false);
        controller.Forget("node-b");
        Assert.Equal([
            """{"type":"controller"}""",
            """{"type":"local","enabled":false}""",
            """{"type":"configure","id":"node-b","name":"Office","workers":2,"enabled":true}""",
            """{"type":"configure","id":"node-a","name":"Desk","workers":1,"enabled":false}""",
            """{"type":"forget","id":"node-b"}""",
        ], requests);
    }

    [Fact]
    public void MalformedRepliesReleaseControlAndAllowRetry()
    {
        var calls = new List<string>();
        var controller = new ClusterController(request =>
        {
            using var doc = JsonDocument.Parse(request);
            calls.Add(doc.RootElement.GetProperty("type").GetString()!);
            return calls.Count switch
            {
                1 => """{"state":"online"}"""u8.ToArray(),
                2 => Snapshot("idle"),
                _ => Snapshot("online", origin: Link),
            };
        });
        controller.Connect(Link);
        Assert.False(controller.Status.Active);
        Assert.NotNull(controller.Status.Error);
        controller.Connect(Link);
        Assert.True(controller.Status.Online);
        Assert.Null(controller.Status.Origin);
        Assert.Equal(["control", "disconnect", "control"], calls);
    }

    [Fact]
    public void NativeBridgeRejectsMalformedControllerTokenWithoutConnecting()
    {
        var controller = new ClusterController();
        controller.Poll();
        Assert.Equal("idle", controller.Status.State);
        controller.Connect(Origin + "/#host=private_sample");
        Assert.Equal("idle", controller.Status.State);
        var native = new ClusterCommand(ClusterCommand.NativeCommand).Read<ControllerSnapshot>(new
        {
            type = "control",
            link = Origin + "/#host=private_sample",
        });
        Assert.NotNull(native);
        Assert.Equal("error", native.State);
        Assert.NotNull(native.Error);
        Assert.DoesNotContain("private_sample", native.Error);
        controller.Disconnect();
        Assert.Equal("idle", controller.Status.State);
    }
}
