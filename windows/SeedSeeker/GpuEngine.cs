using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace SeedSeeker;

/// <summary>What the GPU is doing for one search, as <c>seedfinder_gpu_status</c> numbers it.</summary>
public enum GpuState : long { Off = 0, Starting = 1, Active = 2, Idle = 3, Failed = 4, Unavailable = 5 }

/// <summary>Why a GPU is idle, failed or unavailable; <see cref="Unknown"/> stands for any code this app predates.</summary>
public enum GpuReason : long
{
    Unknown = -1, None = 0,
    NoFilters = 1, LowGain = 2,
    NoAdapter = 10, SoftwareOnly = 11, NotBuilt = 12,
    InitFailed = 20, CheckFailed = 21, DeviceLost = 22, TimedOut = 23, CrashedLastRun = 24,
}

/// <summary>One session's GPU status. The two counters are diagnostics that no view shows.</summary>
public readonly record struct GpuStatus(GpuState State, GpuReason Reason = GpuReason.None, long Screened = 0, long Passed = 0)
{
    /// <summary>
    /// Reads <c>[state, reason, screened, passed]</c>. A state from a newer
    /// engine reads as off, so it can neither claim a speed-up nor report a
    /// failure.
    /// </summary>
    internal static GpuStatus FromRaw(long[] raw)
    {
        var state = Enum.IsDefined((GpuState)raw[0]) ? (GpuState)raw[0] : GpuState.Off;
        var reason = Enum.IsDefined((GpuReason)raw[1]) ? (GpuReason)raw[1] : GpuReason.Unknown;
        return new(state, state == GpuState.Off ? GpuReason.None : reason, raw[2], raw[3]);
    }
}

/// <summary>What the engine knows about this machine's GPU; unknown until it has probed.</summary>
public enum GpuInfoState { Unknown, Ready, Unavailable, Failed }

/// <summary>
/// The <c>seedfinder_gpu_info</c> document. <paramref name="DeviceName"/> comes
/// cleaned for display; <paramref name="Backend"/> is for bug reports only.
/// </summary>
public sealed record GpuInfo(GpuInfoState State, GpuReason Reason = GpuReason.None, string? DeviceName = null, string? Backend = null)
{
    public static GpuInfo Unknown { get; } = new(GpuInfoState.Unknown);
    /// <summary>An engine without GPU support: the app then shows nothing about GPUs at all.</summary>
    public static GpuInfo NotBuilt { get; } = new(GpuInfoState.Unavailable, GpuReason.NotBuilt);

    /// <summary>
    /// Never throws: a document this app cannot read says nothing about the
    /// GPU, which is what <see cref="Unknown"/> means.
    /// </summary>
    public static GpuInfo Parse(string json)
    {
        JsonObject? document;
        try { document = JsonNode.Parse(json) as JsonObject; } catch (JsonException) { return Unknown; }
        var state = Text("state") switch
        {
            "ready" => GpuInfoState.Ready,
            "unavailable" => GpuInfoState.Unavailable,
            "failed" => GpuInfoState.Failed,
            _ => GpuInfoState.Unknown,
        };
        if (state == GpuInfoState.Unknown) return Unknown;
        return new(state, ReadReason(Text("reason")), Text("deviceName"), Text("backend"));

        string? Text(string key) =>
            document?[key] is JsonValue value && value.TryGetValue(out string? text) && !string.IsNullOrWhiteSpace(text) ? text : null;
    }

    private static GpuReason ReadReason(string? name) => name switch
    {
        null => GpuReason.None,
        "noFilters" => GpuReason.NoFilters,
        "lowGain" => GpuReason.LowGain,
        "noAdapter" => GpuReason.NoAdapter,
        "softwareOnly" => GpuReason.SoftwareOnly,
        "notBuilt" => GpuReason.NotBuilt,
        "initFailed" => GpuReason.InitFailed,
        "checkFailed" => GpuReason.CheckFailed,
        "deviceLost" => GpuReason.DeviceLost,
        "timedOut" => GpuReason.TimedOut,
        "crashedLastRun" => GpuReason.CrashedLastRun,
        _ => GpuReason.Unknown,
    };
}

/// <summary>
/// The engine's process-wide GPU controls. The defaults are those of an engine
/// without GPU support, so a fake overrides only what it scripts.
/// </summary>
public interface IGpuEngine
{
    /// <summary>
    /// Sets the mode without touching the GPU; until this is called the GPU
    /// stays off. <paramref name="stateDirectory"/> holds the engine's crash
    /// marker, and null does without one. False when the engine has no GPU
    /// support to configure.
    /// </summary>
    bool Configure(string? stateDirectory, bool enabled) => false;
    /// <summary>Applies at once, also to a running search. Turning off can take 250 ms.</summary>
    void SetMode(bool enabled) { }
    /// <summary>Probes the GPU when the mode is on and it has not yet, which can take seconds.</summary>
    GpuInfo Info() => GpuInfo.NotBuilt;
    /// <summary>Forgets a failure, so the next use probes again.</summary>
    void Retry() { }
}

/// <summary>
/// The shipping engine's GPU controls. An engine library that predates these
/// calls has no such exports; that reads as one built without GPU support
/// instead of stopping the app.
/// </summary>
public sealed class NativeGpuEngine : IGpuEngine
{
    public bool Configure(string? stateDirectory, bool enabled)
    {
        var path = stateDirectory is null ? null : Encoding.UTF8.GetBytes(stateDirectory);
        try { Native.seedfinder_gpu_configure(path, (nuint)(path?.Length ?? 0), Mode(enabled)); return true; }
        catch (EntryPointNotFoundException) { return false; }
    }

    public void SetMode(bool enabled)
    {
        try { Native.seedfinder_gpu_set_mode(Mode(enabled)); } catch (EntryPointNotFoundException) { }
    }

    public GpuInfo Info()
    {
        try
        {
            return Native.seedfinder_gpu_info(out var ptr, out var len) == 0
                ? GpuInfo.Parse(Encoding.UTF8.GetString(NativeEngine.CopyAndFree(ptr, len))) : GpuInfo.Unknown;
        }
        catch (EntryPointNotFoundException) { return GpuInfo.NotBuilt; }
    }

    public void Retry()
    {
        try { Native.seedfinder_gpu_retry(); } catch (EntryPointNotFoundException) { }
    }

    private static int Mode(bool enabled) => enabled ? 1 : 0;
}
