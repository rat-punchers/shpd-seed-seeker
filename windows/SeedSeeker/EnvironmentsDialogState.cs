// SPDX-License-Identifier: GPL-3.0-or-later
using System.Runtime.InteropServices;

namespace SeedSeeker;

/// <summary>Serializes window-scoped ContentDialogs and blocks them once the
/// window has closed, preventing concurrent ShowAsync crashes (0x80000019).</summary>
internal sealed class DialogGate
{
    public const int ContentDialogAlreadyOpenHResult = unchecked((int)0x80000019);

    public bool IsOpen { get; private set; }
    public bool IsClosed { get; private set; }

    public void Close() => IsClosed = true;

    public async Task<T?> TryRunAsync<T>(Func<Task<T>> show) where T : struct
    {
        if (IsClosed || IsOpen) return null;
        IsOpen = true;
        try { return await show(); }
        catch (COMException ex) when (ex.HResult == ContentDialogAlreadyOpenHResult) { return null; }
        finally { IsOpen = false; }
    }

    public async Task<bool> TryRunAsync(Func<Task> show)
    {
        if (IsClosed || IsOpen) return false;
        IsOpen = true;
        try { await show(); return true; }
        catch (COMException ex) when (ex.HResult == ContentDialogAlreadyOpenHResult) { return false; }
        finally { IsOpen = false; }
    }
}

internal readonly record struct InvitationDisplay(
    bool ShowPair, bool EnablePair, bool ShowActions, ClusterInvitation? ActiveInvite, bool Pending);

/// <summary>Preserves the in-flight invitation state across 1-second controller
/// polls until an invitation arrives, the host goes offline, or 10 seconds elapse.</summary>
internal sealed class InviteRequestTracker
{
    public const long RequestTimeoutMs = 10_000;
    public const int MaxHelpers = 16;

    private bool requesting;
    private long deadlineMs;

    public bool IsRequesting => requesting;

    public bool Begin(ControllerSnapshot status, long nowMs)
    {
        if (requesting || !status.Online || status.Peers.Length >= MaxHelpers ||
            status.InvitationAt(nowMs) is not null)
        {
            return false;
        }
        requesting = true;
        deadlineMs = nowMs + RequestTimeoutMs;
        return true;
    }

    public InvitationDisplay Evaluate(ControllerSnapshot status, long nowMs)
    {
        var invite = status.InvitationAt(nowMs);
        if (invite is not null || !status.Online || status.Peers.Length >= MaxHelpers || nowMs >= deadlineMs)
            requesting = false;

        if (invite is not null)
            return new(ShowPair: false, EnablePair: false, ShowActions: true, ActiveInvite: invite, Pending: false);

        var canPair = status.Online && status.Peers.Length < MaxHelpers && !requesting;
        return new(ShowPair: true, EnablePair: canPair, ShowActions: false, ActiveInvite: null, Pending: requesting);
    }

    public void Reset() => requesting = false;
}
