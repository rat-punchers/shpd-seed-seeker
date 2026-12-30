// SPDX-License-Identifier: GPL-3.0-or-later
using System.Text.Json;
using Xunit;

namespace SeedSeeker.Tests;

public sealed class FindRunTests
{
    private const string Origin = "https://desk.test";
    private const string Link = Origin + "/#host=0123456789abcdef0123456789abcdef";
    private static readonly SearchStatus Capped = new(SearchState.Completed, 100, 200, 0, 0.01);

    private sealed class Host
    {
        public string State = "idle";
        public string Address = Origin;
        public bool Waiting;
        public bool Local = true;
        public int Connections;

        public byte[] Send(byte[] request)
        {
            using var doc = JsonDocument.Parse(request);
            switch (doc.RootElement.GetProperty("type").GetString())
            {
                case "control": Connections++; State = "online"; break;
                case "disconnect": State = "idle"; break;
                case "controller": break;
                default: throw new InvalidOperationException();
            }
            return JsonSerializer.SerializeToUtf8Bytes(new
            {
                state = State, origin = State == "idle" ? null : Address, local = Local,
                searching = State == "online", waiting = Waiting, rate = 125.5, peers = Array.Empty<object>(),
            });
        }
    }

    private static NativeSearch UnexpectedStart(byte[] _) => throw new NotSupportedException("Unexpected native start");

    [Fact]
    public async Task LocalFindBlocksControlThroughVerificationAndDraining()
    {
        var host = new Host();
        var controller = new ClusterController(host.Send);
        using (var run = controller.BeginFind())
        {
            Assert.False(run.Distributed);
            Assert.False(controller.CanConnect);
            controller.Connect(Link);
            Assert.Equal(90, run.Rate(90));
            Assert.NotNull(await run.OpenAsync(() => [], _ => new NativeSearch(0)));
            controller.Connect(Link);
            Assert.True(run.NeedsMore(Capped, 100, 3, 5));
            run.Cancel();
            Assert.False(run.NeedsMore(Capped, 100, 3, 5));
            Assert.Null(await run.OpenAsync(() => [], UnexpectedStart));
            controller.Connect(Link);
            Assert.Equal(0, host.Connections);
        }
        Assert.True(controller.CanConnect);
        controller.Connect(Link);
        Assert.Equal(1, host.Connections);
    }

    [Theory]
    [InlineData("cancel")]
    [InlineData("disconnect")]
    [InlineData("error")]
    public async Task StopDuringVerificationPreventsTheFirstHandle(string action)
    {
        var host = new Host();
        var controller = new ClusterController(host.Send);
        controller.Connect(Link);
        using var run = controller.BeginFind();
        if (action == "cancel") run.Cancel();
        else if (action == "disconnect") controller.Disconnect();
        else { host.State = "error"; controller.Poll(); }
        Assert.True(run.Cancelled);
        Assert.False(controller.CanConnect);
        Assert.Null(await run.OpenAsync(() => throw new InvalidOperationException("Prepared after stop"), UnexpectedStart));
        Assert.Null(run.Session);
    }

    [Fact]
    public void LostControllerBetweenTicksCancelsTheStartThatStillShowedACluster()
    {
        var host = new Host();
        var controller = new ClusterController(host.Send);
        controller.Connect(Link);
        host.State = "error";
        using var run = controller.BeginFind();
        Assert.True(run.Distributed);
        Assert.True(run.Cancelled);
        Assert.Equal("error", controller.Status.State);
    }

    [Theory]
    [InlineData("cancel")]
    [InlineData("disconnect")]
    [InlineData("takeover")]
    [InlineData("different host")]
    public async Task StoppingDuringTopUpPreparationRetainsThePreviousSession(string action)
    {
        var host = new Host();
        var controller = new ClusterController(host.Send);
        controller.Connect(Link);
        using var run = controller.BeginFind();
        var previous = await run.OpenAsync(() => [], _ => new NativeSearch(0));
        Assert.NotNull(previous);
        Assert.True(run.NeedsMore(Capped, 100, 3, 5));
        var preparing = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var resume = new ManualResetEventSlim();
        var pending = run.OpenAsync(() =>
        {
            preparing.SetResult();
            Assert.True(resume.Wait(TimeSpan.FromSeconds(10)));
            return [];
        }, UnexpectedStart);
        await preparing.Task.WaitAsync(TimeSpan.FromSeconds(10));
        switch (action)
        {
            case "cancel": run.Cancel(); break;
            case "disconnect": controller.Disconnect(); break;
            case "takeover": host.State = "error"; break; // No UI tick before the worker starts.
            case "different host": host.Address = "https://another.test"; break;
        }
        resume.Set();
        Assert.Null(await pending);
        Assert.True(run.Cancelled);
        Assert.Same(previous, run.Session);
        Assert.False(run.NeedsMore(Capped, 100, 3, 5));
    }

    [Fact]
    public async Task SameControllerMayContinueAfterAResumeHintWhileReconnecting()
    {
        var host = new Host();
        var controller = new ClusterController(host.Send);
        controller.Connect(Link);
        using var run = controller.BeginFind();
        var first = await run.OpenAsync(() => [], _ => new NativeSearch(0));
        host.State = "reconnecting";
        controller.Poll();
        Assert.True(run.NeedsMore(Capped, 100, 3, 5));
        var next = await run.OpenAsync(() => [], _ => new NativeSearch(0));
        Assert.NotNull(next);
        Assert.NotSame(first, next);
        Assert.Same(next, run.Session);
        Assert.False(run.Cancelled);
    }

    [Fact]
    public async Task ControllerLossInsideNativeStartNeverPublishesAFallbackSession()
    {
        var host = new Host();
        var controller = new ClusterController(host.Send);
        controller.Connect(Link);
        using var run = controller.BeginFind();
        var opened = await run.OpenAsync(() => [], _ =>
        {
            host.State = "error";
            return new NativeSearch(0);
        });
        Assert.Null(opened);
        Assert.Null(run.Session);
        Assert.True(run.Cancelled);
    }

    [Fact]
    public void WaitingOrDisablingEveryWorkerClearsTheDistributedRate()
    {
        var host = new Host();
        var controller = new ClusterController(host.Send);
        controller.Connect(Link);
        using var run = controller.BeginFind();
        Assert.Equal(125.5, run.Rate(90));
        host.Waiting = true;
        controller.Poll();
        Assert.Equal(0, run.Rate(90));
        host.Waiting = false;
        host.Local = false;
        controller.Poll();
        Assert.Equal(0, run.Rate(90));
        host.Local = true;
        controller.Poll();
        Assert.Equal(125.5, run.Rate(90));
        run.Cancel();
        Assert.Equal(0, run.Rate(90));
    }
}
