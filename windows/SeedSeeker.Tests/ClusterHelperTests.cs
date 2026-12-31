// SPDX-License-Identifier: GPL-3.0-or-later
using System.Text.Json;
using Xunit;

namespace SeedSeeker.Tests;

public sealed class ClusterHelperTests
{
    private const string HostAddress = "192.168.1.20:46003";
    private const string HostOrigin = "http://192.168.1.20:46003";
    private const string Room = "AbCdEfGhIjKlMnOpQrStUvWx";
    private const string Token = "0123456789abcdef0123456789abcdef";
    private const string Link = "http://127.0.0.1:46003/join#join=" + Token;
    private static readonly byte[] Idle = Snapshot("idle");
    private static byte[] Snapshot(string state) => JsonSerializer.SerializeToUtf8Bytes(new
    {
        state, name = "Desk", workers = 2, capacity = 2, active = 0,
        tested = 0, matches = 0, rate = 0, error = (string?)null,
    });

    [Fact]
    public void NormalizesOpenHelperAddressesAndRejectsMalformedTargets()
    {
        Assert.Equal(HostOrigin, ClusterHelper.Destination("192.168.1.20"));
        Assert.Equal(HostOrigin, ClusterHelper.Destination(HostAddress));
        Assert.Equal(HostOrigin, ClusterHelper.Destination(HostOrigin));
        Assert.Equal(HostOrigin, ClusterHelper.Destination(HostOrigin + "/join"));
        Assert.Equal("http://100.64.1.2:46003", ClusterHelper.Destination("http://100.64.1.2:46003"));
        Assert.Equal("https://host.test", ClusterHelper.Destination("https://host.test"));
        Assert.Equal("https://host.test:8443", ClusterHelper.Destination("https://host.test:8443/join"));
        Assert.Equal("http://127.0.0.1:46003", ClusterHelper.Destination(Link));
        Assert.Equal("http://10.0.0.5:46003", ClusterHelper.Destination($"http://10.0.0.5:46003/join#join={Token}"));
        Assert.Equal("http://172.16.0.1:46003", ClusterHelper.Destination($"http://172.16.0.1:46003/join#join={Token}"));
        Assert.Equal(HostOrigin, ClusterHelper.Destination($"{HostOrigin}/join#join={Token}"));
        Assert.Equal("http://100.64.1.2:46003", ClusterHelper.Destination($"http://100.64.1.2:46003/join#join={Token}"));
        Assert.Equal("https://host.test", ClusterHelper.Destination($"https://host.test/join#join={Token}"));
        Assert.Equal("https://host.test", ClusterHelper.Destination($"https://host.test/join?room={Room}#join={Token}"));
        Assert.Null(ClusterHelper.Destination($"https://host.test/join?room={Room}"));
        Assert.Null(ClusterHelper.Destination($"https://host.test/join?room=short#join={Token}"));
        Assert.Null(ClusterHelper.Destination($"https://host.test/join?room={Room}&extra=1#join={Token}"));
        Assert.Null(ClusterHelper.Destination($"https://host.test/#host={Token}"));
        Assert.Null(ClusterHelper.Destination("https://host.test/#host=example"));
        Assert.Null(ClusterHelper.Destination("https://name:password@host.test/join"));
        Assert.Null(ClusterHelper.Destination($"https://name:password@host.test/join#join={Token}"));
        Assert.Null(ClusterHelper.Destination("https://host.test/join?token=example"));
        Assert.Null(ClusterHelper.Destination($"https://host.test/join?token={Token}#join={Token}"));
        Assert.Null(ClusterHelper.Destination("http://127.0.0.1:46003/join#join=sample"));
        Assert.Null(ClusterHelper.Destination("https://host.test/join#join=short"));
        Assert.Null(ClusterHelper.Destination($"https://host.test/join#join={Token}x"));
        Assert.Null(ClusterHelper.Destination("https://host.test/join#join="));
        Assert.Null(ClusterHelper.Destination("http://example.com:46003"));
        Assert.Null(ClusterHelper.Destination("http://8.8.8.8:46003"));
        Assert.Null(ClusterHelper.Destination($"http://localhost:46003/join#join={Token}"));
        Assert.Null(ClusterHelper.Destination($"http://[::1]:46003/join#join={Token}"));
        Assert.Null(ClusterHelper.Destination($"http://8.8.8.8:46003/join#join={Token}"));
        Assert.Null(ClusterHelper.Destination($"http://example.com/join#join={Token}"));
        Assert.Null(ClusterHelper.Destination($"http://0127.0.0.1:46003/join#join={Token}"));
        Assert.Null(ClusterHelper.Destination($"http://172.32.0.1:46003/join#join={Token}"));
        Assert.Null(ClusterHelper.Destination($"http://100.128.0.1:46003/join#join={Token}"));
        Assert.Null(ClusterHelper.Destination("192.168.1.20:0"));
        Assert.Null(ClusterHelper.Destination($"{HostOrigin}//join"));
        Assert.Null(ClusterHelper.Destination("not a host"));
        Assert.Null(ClusterHelper.Destination(""));
    }

    [Theory]
    [InlineData(1, 1)]
    [InlineData(8, 8)]
    [InlineData(64, 64)]
    [InlineData(2048, 1024)]
    public void RejectsInvalidNamesAddressesAndLimitsBeforeSending(int processors, int limit)
    {
        using var helper = new ClusterHelper(processors, request =>
        {
            Assert.Equal("""{"type":"status"}"""u8.ToArray(), request);
            return Idle;
        });
        Assert.Equal(limit, helper.WorkerLimit);
        var forty = new string('a', 38) + "🌱";
        Assert.True(ClusterHelper.ValidName($"  {forty}  "));
        helper.Join(HostAddress, " ", 1);
        helper.Join(HostAddress, forty + "b", 1);
        helper.Join(HostAddress, "Desk", 0);
        helper.Join(HostAddress, "Desk", limit + 1);
        helper.Join("invalid", "Desk", 1);
        helper.Join("http://127.0.0.1:46003/join#join=legacy", "Desk", 1);
        Assert.True(helper.Status.CanJoin);
    }

    [Fact]
    public void JoinsWithAddressAndReadsControllerChanges()
    {
        var calls = new List<string>();
        var helper = new ClusterHelper(8, request =>
        {
            using var doc = JsonDocument.Parse(request);
            var root = doc.RootElement;
            var type = root.GetProperty("type").GetString()!;
            calls.Add(type);
            if (type == "join")
            {
                Assert.Equal(HostAddress, root.GetProperty("address").GetString());
                Assert.Equal("Desk 🌱", root.GetProperty("name").GetString());
                Assert.Equal(2, root.GetProperty("capacity").GetInt32());
                return Snapshot("connecting");
            }
            Assert.Single(root.EnumerateObject());
            return calls.Count switch
            {
                3 => """{"state":"searching","name":"Renamed","workers":1,"capacity":2,"active":1,"tested":18446744073709551615,"matches":5000000000,"rate":250.5,"error":null}"""u8.ToArray(),
                4 => Snapshot("disabled"),
                5 => Snapshot("reconnecting"),
                _ => Idle,
            };
        });
        helper.Poll();
        helper.Address = $" {HostAddress} ";
        helper.DeviceName = "  Desk 🌱 ";
        helper.Capacity = 2;
        helper.Join();
        Assert.Equal("connecting", helper.Status.State);
        helper.Join(HostOrigin);
        helper.Poll();
        Assert.Equal(new ClusterSnapshot("searching", "Renamed", 1, 2, 1, ulong.MaxValue, 5_000_000_000, 250.5, null), helper.Status);
        helper.Poll();
        Assert.Equal("Disabled by controller", helper.Status.Description);
        Assert.False(helper.Status.CanJoin);
        helper.Poll();
        Assert.Equal("reconnecting", helper.Status.State);
        helper.Dispose();
        helper.Dispose();
        helper.Poll();
        helper.Join(HostAddress, "Closed", 1);
        Assert.Equal(["status", "join", "status", "status", "status", "leave"], calls);
    }

    [Fact]
    public async Task DiscoversNearbyHostsOffTheCallingThreadAndFiltersMalformedEntries()
    {
        var gate = new ManualResetEventSlim();
        var calls = 0;
        using var helper = new ClusterHelper(4, request =>
        {
            using var doc = JsonDocument.Parse(request);
            var type = doc.RootElement.GetProperty("type").GetString()!;
            if (type == "status" || type == "leave") return Idle;
            Assert.Equal("discover", type);
            Interlocked.Increment(ref calls);
            gate.Wait(TimeSpan.FromSeconds(5));
            return JsonSerializer.SerializeToUtf8Bytes(new
            {
                hosts = new object[]
                {
                    new { name = " Desk ", origin = HostOrigin, source = "lan", peers = 1, compatible = true },
                    new { name = "Mac", origin = "http://100.64.0.2:46003", source = "tailnet", peers = 3, compatible = false },
                    new { name = "", origin = HostOrigin, source = "lan", peers = 0, compatible = true },
                    new { name = "BadOrigin", origin = "file:///tmp", source = "lan", peers = 0, compatible = true },
                },
            });
        });

        var pending = helper.DiscoverAsync();
        Assert.True(helper.Discovering);
        // Overlapping discover returns immediately without firing a second probe.
        Assert.Empty(await helper.DiscoverAsync());
        gate.Set();
        var hosts = await pending;

        Assert.False(helper.Discovering);
        Assert.Equal(1, calls);
        Assert.Equal(2, hosts.Count);
        Assert.Equal(new DiscoveredHost("Desk", HostOrigin, "lan", 1, true), hosts[0]);
        Assert.Equal("LAN", hosts[0].SourceLabel);
        Assert.Equal("1 helper", hosts[0].PeerSummary);
        Assert.Equal(new DiscoveredHost("Mac", "http://100.64.0.2:46003", "tailnet", 3, false), hosts[1]);
        Assert.Equal("Tailnet", hosts[1].SourceLabel);
        Assert.Equal("3 helpers", hosts[1].PeerSummary);
    }

    [Fact]
    public void UnreadableStatusStopsTheHelperAndAllowsRejoining()
    {
        var commands = new List<string>();
        using var helper = new ClusterHelper(2, request =>
        {
            using var doc = JsonDocument.Parse(request);
            var type = doc.RootElement.GetProperty("type").GetString()!;
            commands.Add(type);
            if (type == "join") return Snapshot("ready");
            return commands.Count == 3 ? "invalid"u8.ToArray() : Idle;
        });
        helper.Join(HostOrigin);
        Assert.Equal("Ready for searches", helper.Status.Description);
        helper.Poll();
        Assert.True(helper.Status.CanJoin);
        Assert.NotNull(helper.Status.Error);
        Assert.Equal(["status", "join", "status", "leave"], commands);
        helper.Join(HostAddress, "Desk", 1);
        helper.Stop();
        Assert.Equal("idle", helper.Status.State);
        Assert.Equal(["status", "join", "status", "leave", "join", "leave"], commands);
    }

    [Fact]
    public void NativeBridgeRejectsPublicHttpAddressWithoutConnecting()
    {
        using var helper = new ClusterHelper();
        Assert.Equal("idle", helper.Status.State);
        helper.Join("http://8.8.8.8:46003", "Desk", 1);
        Assert.Equal("idle", helper.Status.State);
        helper.Join("http://127.0.0.1:46003/join#join=sample", "Desk", 1);
        Assert.Equal("idle", helper.Status.State);
        var publicHttp = new ClusterCommand(ClusterCommand.NativeCommand).Read<ClusterSnapshot>(new
        {
            type = "join",
            address = "http://8.8.8.8:46003",
            name = "Desk",
            capacity = 1,
        });
        Assert.NotNull(publicHttp);
        Assert.Equal("error", publicHttp.State);
        Assert.NotNull(publicHttp.Error);
        var malformed = new ClusterCommand(ClusterCommand.NativeCommand).Read<ClusterSnapshot>(new
        {
            type = "join",
            link = "http://127.0.0.1:46003/join#join=sample",
            name = "Desk",
            capacity = 1,
        });
        Assert.NotNull(malformed);
        Assert.Equal("error", malformed.State);
        Assert.NotNull(malformed.Error);
        Assert.DoesNotContain("sample", malformed.Error);
        helper.Stop();
        Assert.Equal("idle", helper.Status.State);
    }
}
