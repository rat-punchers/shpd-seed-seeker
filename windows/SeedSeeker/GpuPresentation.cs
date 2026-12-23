namespace SeedSeeker;

/// <summary>
/// Everything the window shows about the GPU, worked out in one place from the
/// saved choice, what the engine knows about the machine and how the current
/// or last search went. The wording is shared by every platform.
/// </summary>
/// <param name="StatusLine">The line under the switch, or null for none.</param>
/// <param name="CanRetry">Whether the status line gets its Try Again button.</param>
/// <param name="TagVisible">Whether the live status carries the GPU tag.</param>
/// <param name="TagLabel">The tag's tooltip and accessibility label.</param>
public sealed record GpuPresentation(
    bool RowVisible, bool SwitchEnabled, bool SwitchOn, string? StatusLine, bool CanRetry, bool TagVisible, string TagLabel)
{
    /// <param name="scanning">Whether <paramref name="status"/> belongs to a search still running.</param>
    public static GpuPresentation Of(bool enabled, GpuInfo info, GpuStatus status, bool scanning)
    {
        var device = info.DeviceName ?? "Your GPU";
        var view = new GpuPresentation(true, true, enabled, null, false, false, $"{device} is ruling out seeds that can't match.");
        if (Unavailable(info, status) is { } reason)
            return view with
            {
                RowVisible = reason != GpuReason.NotBuilt, SwitchEnabled = false, SwitchOn = false,
                StatusLine = "No supported graphics chip found.",
            };
        if (!enabled) return view;
        if (Failure(info, status) is { } failure)
            return failure == GpuReason.CheckFailed
                ? view with { StatusLine = $"{device} gave different results in a check, so searches use the CPU." }
                : view with { StatusLine = "Stopped after a graphics driver problem. Searches use the CPU.", CanRetry = true };
        return view with
        {
            TagVisible = scanning && status.State == GpuState.Active,
            // Until the machine's own answer arrives there is no device to name.
            StatusLine = info.State == GpuInfoState.Unknown ? null : status.State switch
            {
                GpuState.Active => scanning ? $"{device} · speeding up this search" : $"{device} · sped up the last search",
                GpuState.Idle => $"{device} · not used for {(scanning ? "this" : "the last")} search, because it wouldn't be faster",
                _ => device,
            },
        };
    }

    private static GpuReason? Unavailable(GpuInfo info, GpuStatus status) =>
        info.State == GpuInfoState.Unavailable ? info.Reason
        : status.State == GpuState.Unavailable ? status.Reason : null;

    /// <summary>
    /// A search's own outcome is newer than the machine's answer, so an earlier
    /// failure only counts while no search has got past it.
    /// </summary>
    private static GpuReason? Failure(GpuInfo info, GpuStatus status) => status.State switch
    {
        GpuState.Failed => status.Reason,
        GpuState.Off when info.State == GpuInfoState.Failed => info.Reason,
        _ => null,
    };
}
