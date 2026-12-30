// SPDX-License-Identifier: GPL-3.0-or-later
using System.Text.Json;
using Xunit;

namespace SeedSeeker.Tests;

public sealed class ClusterHelperTests
{
    private const string Link = "http://127.0.0.1:46003/join#join=sample";
    private static readonly byte[] Idle = Snapshot("idle");
    private static byte[] Snapshot(string state) => JsonSerializer.SerializeToUtf8Bytes(new
    {
        state, name = "Desk", workers = 2, capacity = 2, active = 0,
        tested = 0, matches = 0, rate = 0, error = (string?)null,
    });

    [Fact]
    public void ShowsOnlyTheOriginOfAHelperLink()
    {
        Assert.Equal("http://127.0.0.1:46003", ClusterHelper.Destination(Link));
        Assert.Equal("https://host.test", ClusterHelper.Destination("https://host.test/join#join=example"));
        Assert.Null(ClusterHelper.Destination("https://host.test/#host=example"));
        Assert.Null(ClusterHelper.Destination("https://name:password@host.test/join#join=example"));
        Assert.Null(ClusterHelper.Destination("https://host.test/join?token=example#join=example"));
        Assert.Null(ClusterHelper.Destination("https://host.test/join#join="));
        Assert.Null(ClusterHelper.Destination("not a link"));
    }

    [Theory]
    [InlineData(1, 1)]
    [InlineData(8, 8)]
    [InlineData(64, 64)]
    [InlineData(2048, 1024)]
    public void RejectsInvalidNamesAndLimitsBeforeSending(int processors, int limit)
    {
        using var helper = new ClusterHelper(processors, request =>
        {
            Assert.Equal("""{"type":"status"}"""u8.ToArray(), request);
            return Idle;
        });
        Assert.Equal(limit, helper.WorkerLimit);
        var forty = new string('a', 38) + "🌱";
        Assert.True(ClusterHelper.ValidName($"  {forty}  "));
        helper.Join(Link, " ", 1);
        helper.Join(Link, forty + "b", 1);
        helper.Join(Link, "Desk", 0);
        helper.Join(Link, "Desk", limit + 1);
        helper.Join("invalid", "Desk", 1);
        Assert.True(helper.Status.CanJoin);
    }

    [Fact]
    public void ReadsControllerChangesAndSendsTheLinkOnlyOnce()
    {
        var calls = new List<string>();
        byte[]? join = null;
        var helper = new ClusterHelper(8, request =>
        {
            using var doc = JsonDocument.Parse(request);
            var root = doc.RootElement;
            var type = root.GetProperty("type").GetString()!;
            calls.Add(type);
            if (type == "join")
            {
                join = request;
                Assert.Equal(Link, root.GetProperty("link").GetString());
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
        helper.Join($" {Link} ", "  Desk 🌱 ", 2);
        Assert.All(Assert.IsType<byte[]>(join), b => Assert.Equal(0, b));
        Assert.Equal("connecting", helper.Status.State);
        helper.Join(Link, "Second", 3);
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
        helper.Join(Link, "Closed", 1);
        Assert.Equal(["status", "join", "status", "status", "status", "leave"], calls);
    }

    [Fact]
    public void UnreadableStatusStopsTheHelperAndAllowsAnotherPairing()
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
        helper.Join(Link, "Desk", 1);
        Assert.Equal("Ready for searches", helper.Status.Description);
        helper.Poll();
        Assert.True(helper.Status.CanJoin);
        Assert.NotNull(helper.Status.Error);
        Assert.Equal(["status", "join", "status", "leave"], commands);
        helper.Join(Link, "Desk", 1);
        helper.Stop();
        Assert.Equal("idle", helper.Status.State);
        Assert.Equal(["status", "join", "status", "leave", "join", "leave"], commands);
    }

    [Fact]
    public void NativeBridgeRejectsMalformedTokenWithoutConnecting()
    {
        using var helper = new ClusterHelper();
        Assert.Equal("idle", helper.Status.State);
        helper.Join(Link, "Desk", 1);
        Assert.Equal("error", helper.Status.State);
        Assert.True(helper.Status.CanJoin);
        Assert.NotNull(helper.Status.Error);
        Assert.DoesNotContain("sample", helper.Status.Error);
        helper.Stop();
        Assert.Equal("idle", helper.Status.State);
    }
}
