// SPDX-License-Identifier: GPL-3.0-or-later
using System.Runtime.InteropServices;
using Xunit;

namespace SeedSeeker.Tests;

public sealed class EnvironmentsDialogStateTests
{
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
}
