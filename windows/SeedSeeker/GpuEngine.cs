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

/// <summary>One session's GPU status.</summary>
public readonly record struct GpuStatus(GpuState State, GpuReason Reason = GpuReason.None)
{
    /// <summary>
    /// Reads <c>[state, reason, screened, passed]</c>; the counters are not
    /// used. A state from a newer engine reads as off, so it can neither claim
    /// a speed-up nor report a failure.
    /// </summary>
    internal static GpuStatus FromRaw(long[] raw)
    {
        var state = Enum.IsDefined((GpuState)raw[0]) ? (GpuState)raw[0] : GpuState.Off;
        var reason = Enum.IsDefined((GpuReason)raw[1]) ? (GpuReason)raw[1] : GpuReason.Unknown;
        return new(state, state == GpuState.Off ? GpuReason.None : reason);
    }
}

/// <summary>What the engine knows about this machine's GPU; unknown until it has probed.</summary>
public enum GpuInfoState { Unknown, Ready, Unavailable, Failed }

/// <summary>
/// The <c>seedfinder_gpu_info</c> document. <paramref name="DeviceName"/> comes
/// cleaned for display.
/// </summary>
public sealed record GpuInfo(GpuInfoState State, GpuReason Reason = GpuReason.None, string? DeviceName = null)
{
    public static GpuInfo Unknown { get; } = new(GpuInfoState.Unknown);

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
        return new(state, ReadReason(Text("reason")), Text("deviceName"));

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

/// <summary>The engine's process-wide GPU controls.</summary>
public interface IGpuEngine
{
    /// <summary>
    /// Sets the mode without touching the GPU; until this is called the GPU
    /// stays off. <paramref name="stateDirectory"/> holds the engine's crash
    /// marker, and null does without one.
    /// </summary>
    void Configure(string? stateDirectory, bool enabled);
    /// <summary>Applies at once, also to a running search. Turning off can take 250 ms.</summary>
    void SetMode(bool enabled);
    /// <summary>Probes the GPU when the mode is on and it has not yet, which can take seconds.</summary>
    GpuInfo Info();
    /// <summary>Forgets a failure, so the next use probes again.</summary>
    void Retry();
}

/// <summary>The shipping engine's GPU controls.</summary>
public sealed class NativeGpuEngine : IGpuEngine
{
    public void Configure(string? stateDirectory, bool enabled)
    {
        var path = stateDirectory is null ? null : Encoding.UTF8.GetBytes(stateDirectory);
        Native.seedfinder_gpu_configure(path, (nuint)(path?.Length ?? 0), Mode(enabled));
    }

    public void SetMode(bool enabled) => Native.seedfinder_gpu_set_mode(Mode(enabled));

    public GpuInfo Info() => Native.seedfinder_gpu_info(out var ptr, out var len) == 0
        ? GpuInfo.Parse(Encoding.UTF8.GetString(NativeEngine.CopyAndFree(ptr, len))) : GpuInfo.Unknown;

    public void Retry() => Native.seedfinder_gpu_retry();

    private static int Mode(bool enabled) => enabled ? 1 : 0;
}
