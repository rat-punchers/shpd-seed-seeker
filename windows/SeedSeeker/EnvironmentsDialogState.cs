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
