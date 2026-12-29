// SPDX-License-Identifier: GPL-3.0-or-later
using System.Net;
using System.Net.Sockets;
using Xunit;

namespace SeedSeeker.Tests;

// The controller changes routing for every native search in this process.
[CollectionDefinition(nameof(NativeClusterSearchTests), DisableParallelization = true)]
public sealed class NativeClusterCollection { }

[Collection(nameof(NativeClusterSearchTests))]
public sealed class NativeClusterSearchTests
{
    [Fact]
    public async Task FreshAndResumedFindUseTheControllerAndKeepTheirCheckpoints()
    {
        // Reserve a loopback port without listening. While reconnecting the
        // controller still schedules local CPU work and needs no external host.
        using var reserved = new Socket(AddressFamily.InterNetwork, SocketType.Stream, ProtocolType.Tcp);
        reserved.Bind(new IPEndPoint(IPAddress.Loopback, 0));
        var origin = $"http://{reserved.LocalEndPoint}";
        var controller = new ClusterController();
        var query = new QuerySettings { Requirements = new([new ItemRequirement { Kind = ItemKind.Wand }]) };
        try
        {
            controller.Connect($"{origin}/#host={new string('a', 32)}");
            Assert.True(controller.Status.Active);
            Assert.Equal(origin, controller.Status.Origin);
            using (var helper = new ClusterHelper())
            {
                helper.Join($"{origin}/join#join={new string('b', 32)}", "Desk", 1);
                Assert.Equal("error", helper.Status.State);
            }

            controller.SetLocal(false);
            using (var run = controller.BeginFind())
            {
                var start = Assert.IsType<NativeSearch>(await run.OpenAsync(query, 1, null));
                Assert.True(controller.Status.Searching);
                Assert.False(controller.Status.Local);
                run.Cancel();
                Assert.Equal(SearchState.Cancelled, start.Status().State);
                Assert.Equal(0, start.Status().Scanned);
            }

            using (var run = controller.BeginFind())
            {
                var resumed = Assert.IsType<NativeSearch>(await run.OpenAsync(query, 1, (0, 8)));
                Assert.True(controller.Status.Searching);
                controller.SetLocal(true);
                var recipes = new List<SeedResult>();
                Assert.True(SpinWait.SpinUntil(() =>
                {
                    recipes.AddRange(resumed.PollRecipes(8));
                    return resumed.Status().State != SearchState.Running;
                }, TimeSpan.FromSeconds(8)));
                Assert.Equal(SearchState.Completed, resumed.Status().State);
                Assert.Equal(8, resumed.Status().Scanned);
                Assert.Equal((8L, 0L), resumed.ResumeHint());
                controller.Poll();
                Assert.NotEmpty(recipes);
                Assert.Equal(8UL, controller.Status.Tested);
                Assert.Equal(8UL, controller.Status.LocalTested);
                Assert.Equal((ulong)recipes.Count, controller.Status.Matches);
            }

            controller.SetLocal(false);
            using var pending = controller.BeginFind();
            var outstanding = Assert.IsType<NativeSearch>(await pending.OpenAsync(query, 1, (22, 8)));
            controller.Disconnect();
            Assert.True(pending.Cancelled);
            Assert.Null(await pending.OpenAsync(query, 1, (22, 8)));
            Assert.Equal(SearchState.Cancelled, outstanding.Status().State);
            Assert.Equal((22L, 8L), outstanding.ResumeHint());
        }
        finally { ClusterCommand.Shutdown(); }
    }
}
