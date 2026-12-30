// SPDX-License-Identifier: GPL-3.0-or-later
using System.Runtime.InteropServices;
using Xunit;

namespace SeedSeeker.Tests;

public sealed class EnvironmentsDialogStateTests
{
    private const string Origin = "http://127.0.0.1:46003";
    private const string InvitationLink = Origin + "/join#join=one_time";

    private static ControllerSnapshot Snapshot(
        string state = "online", ClusterInvitation? invite = null, int peerCount = 0) =>
        new(
            state, Origin, null, true, false, false, 0, 0, 0, 0, 0, 0, invite,
            Enumerable.Range(0, peerCount).Select(i =>
                new ClusterPeer($"p-{i}", "native", $"Node {i}", 1, 2, true, true, 0, 0, 0, 0, null)).ToArray());

    [Fact]
    public async Task DialogGateRejectsConcurrentCallBeforeRunningDelegate()
    {
        var gate = new DialogGate();
        var release = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var entries = 0;

        var first = gate.TryRunAsync(async () =>
        {
            entries++;
            await release.Task;
        });
        Assert.True(gate.IsOpen);

        var secondRan = await gate.TryRunAsync(() =>
        {
            entries++;
            return Task.CompletedTask;
        });
        var valueResult = await gate.TryRunAsync(() =>
        {
            entries++;
            return Task.FromResult(42);
        });

        Assert.False(secondRan);
        Assert.Null(valueResult);
        Assert.Equal(1, entries);

        release.SetResult();
        Assert.True(await first);
        Assert.False(gate.IsOpen);

        Assert.Equal(7, await gate.TryRunAsync(() => Task.FromResult(7)));
    }

    [Fact]
    public async Task DialogGateBlocksAfterWindowClose()
    {
        var gate = new DialogGate();
        gate.Close();
        var entries = 0;

        Assert.False(await gate.TryRunAsync(() => { entries++; return Task.CompletedTask; }));
        Assert.Null(await gate.TryRunAsync(() => { entries++; return Task.FromResult(1); }));
        Assert.Equal(0, entries);
    }

    [Fact]
    public async Task DialogGateCatchesAlreadyOpenComExceptionAndResets()
    {
        var gate = new DialogGate();
        var alreadyOpen = new COMException("ContentDialog already open", DialogGate.ContentDialogAlreadyOpenHResult);

        Assert.False(await gate.TryRunAsync(() => Task.FromException(alreadyOpen)));
        Assert.False(gate.IsOpen);
        Assert.Null(await gate.TryRunAsync<int>(() => Task.FromException<int>(alreadyOpen)));
        Assert.False(gate.IsOpen);

        var other = new COMException("Other COM failure", unchecked((int)0x80004005));
        await Assert.ThrowsAsync<COMException>(() => gate.TryRunAsync(() => Task.FromException(other)));
        Assert.False(gate.IsOpen);

        Assert.True(await gate.TryRunAsync(() => Task.CompletedTask));
    }

    [Fact]
    public void InviteTrackerPreservesPendingStateAcrossPollsUntilInviteArrives()
    {
        var tracker = new InviteRequestTracker();
        var online = Snapshot("online");
        const long start = 100_000;

        Assert.True(tracker.Begin(online, start));
        Assert.False(tracker.Begin(online, start + 100));

        // 1-second polls while host hasn't replied keep Pair disabled and Pending true.
        for (var elapsed = 1_000; elapsed <= 9_000; elapsed += 1_000)
        {
            var pending = tracker.Evaluate(online, start + elapsed);
            Assert.True(pending.ShowPair);
            Assert.False(pending.EnablePair);
            Assert.False(pending.ShowActions);
            Assert.True(pending.Pending);
            Assert.Null(pending.ActiveInvite);
        }

        // Arriving invitation clears pending state and switches to Copy/Revoke actions.
        var invite = new ClusterInvitation { Link = InvitationLink, ExpiresAt = start + 300_000 };
        var arrived = tracker.Evaluate(Snapshot("online", invite), start + 9_500);
        Assert.False(tracker.IsRequesting);
        Assert.False(arrived.ShowPair);
        Assert.True(arrived.ShowActions);
        Assert.False(arrived.Pending);
        Assert.Same(invite, arrived.ActiveInvite);
    }

    [Fact]
    public void InviteTrackerClearsOnOfflineFullOrTimeout()
    {
        var tracker = new InviteRequestTracker();
        const long start = 200_000;

        Assert.True(tracker.Begin(Snapshot("online"), start));
        var offline = tracker.Evaluate(Snapshot("reconnecting"), start + 1_000);
        Assert.False(tracker.IsRequesting);
        Assert.False(offline.Pending);
        Assert.False(offline.EnablePair);

        Assert.True(tracker.Begin(Snapshot("online"), start + 2_000));
        var full = tracker.Evaluate(Snapshot("online", peerCount: InviteRequestTracker.MaxHelpers), start + 3_000);
        Assert.False(tracker.IsRequesting);
        Assert.False(full.Pending);
        Assert.False(full.EnablePair);

        Assert.True(tracker.Begin(Snapshot("online"), start + 4_000));
        var expired = tracker.Evaluate(Snapshot("online"), start + 4_000 + InviteRequestTracker.RequestTimeoutMs);
        Assert.False(tracker.IsRequesting);
        Assert.False(expired.Pending);
        Assert.True(expired.EnablePair);
    }

    [Fact]
    public void InviteTrackerRejectsBeginWhenUnavailableOrActive()
    {
        var tracker = new InviteRequestTracker();
        const long now = 50_000;

        Assert.False(tracker.Begin(Snapshot("reconnecting"), now));
        Assert.False(tracker.Begin(Snapshot("online", peerCount: InviteRequestTracker.MaxHelpers), now));
        Assert.False(tracker.Begin(Snapshot("online", new ClusterInvitation { Link = InvitationLink, ExpiresAt = now + 60_000 }), now));
        Assert.False(tracker.IsRequesting);
    }
}
