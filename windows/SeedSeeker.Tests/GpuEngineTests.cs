using System.Collections.ObjectModel;
using System.Text;
using Xunit;

namespace SeedSeeker.Tests;

/// <summary>
/// Reading the engine's GPU answers, and the bindings themselves. Nothing here
/// turns the GPU on: the test process stays in mode off throughout.
/// </summary>
public sealed class GpuEngineTests
{
    [Fact]
    public void TheInfoDocumentReads()
    {
        Assert.Equal(new GpuInfo(GpuInfoState.Ready, GpuReason.None, "Apple M4 Pro"),
            GpuInfo.Parse("""{ "state": "ready", "reason": null, "deviceName": "Apple M4 Pro", "backend": "metal" }"""));
        Assert.Equal(new GpuInfo(GpuInfoState.Failed, GpuReason.DeviceLost, "Adreno 640"),
            GpuInfo.Parse("""{ "state": "failed", "reason": "deviceLost", "deviceName": "Adreno 640", "backend": "vulkan" }"""));
        Assert.Equal(new GpuInfo(GpuInfoState.Unavailable, GpuReason.NotBuilt),
            GpuInfo.Parse("""{ "state": "unavailable", "reason": "notBuilt", "deviceName": null, "backend": null }"""));
        Assert.Equal(GpuInfo.Unknown,
            GpuInfo.Parse("""{ "state": "unknown", "reason": null, "deviceName": null, "backend": null }"""));
    }

    [Theory]
    [InlineData("noFilters", GpuReason.NoFilters)]
    [InlineData("lowGain", GpuReason.LowGain)]
    [InlineData("noAdapter", GpuReason.NoAdapter)]
    [InlineData("softwareOnly", GpuReason.SoftwareOnly)]
    [InlineData("notBuilt", GpuReason.NotBuilt)]
    [InlineData("initFailed", GpuReason.InitFailed)]
    [InlineData("checkFailed", GpuReason.CheckFailed)]
    [InlineData("deviceLost", GpuReason.DeviceLost)]
    [InlineData("timedOut", GpuReason.TimedOut)]
    [InlineData("crashedLastRun", GpuReason.CrashedLastRun)]
    [InlineData("somethingNew", GpuReason.Unknown)]
    // Neither an enum name in another case nor a bare number is a reason.
    [InlineData("DeviceLost", GpuReason.Unknown)]
    [InlineData("21", GpuReason.Unknown)]
    public void EveryReasonNameReads(string name, GpuReason reason) =>
        Assert.Equal(reason, GpuInfo.Parse($$"""{ "state": "failed", "reason": "{{name}}" }""").Reason);

    [Theory]
    [InlineData("")]
    [InlineData("not json")]
    [InlineData("[]")]
    [InlineData("null")]
    [InlineData("{}")]
    [InlineData("""{ "state": 3 }""")]
    [InlineData("""{ "state": "somethingNew", "reason": "deviceLost", "deviceName": "X" }""")]
    public void AnUnreadableOrNewerDocumentIsNoAnswer(string json) => Assert.Equal(GpuInfo.Unknown, GpuInfo.Parse(json));

    [Theory]
    [InlineData("null")]
    [InlineData("\"  \"")]
    [InlineData("7")]
    public void AMissingDeviceNameIsNull(string name) =>
        Assert.Null(GpuInfo.Parse($$"""{ "state": "ready", "deviceName": {{name}} }""").DeviceName);

    [Fact]
    public void AStatusReadsWithUnknownCodesMadeHarmless()
    {
        Assert.Equal(new GpuStatus(GpuState.Active), GpuStatus.FromRaw([2, 0, 4096, 12]));
        Assert.Equal(new GpuStatus(GpuState.Idle, GpuReason.LowGain), GpuStatus.FromRaw([3, 2, 0, 0]));
        Assert.Equal(new GpuStatus(GpuState.Failed, GpuReason.CrashedLastRun), GpuStatus.FromRaw([4, 24, 0, 0]));
        // A newer reason still reads as a failure; a newer state reads as off.
        Assert.Equal(new GpuStatus(GpuState.Failed, GpuReason.Unknown), GpuStatus.FromRaw([4, 99, 0, 0]));
        Assert.Equal(new GpuStatus(GpuState.Off), GpuStatus.FromRaw([6, 20, 0, 0]));
        Assert.Equal(new GpuStatus(GpuState.Off), GpuStatus.FromRaw([-1, 0, 0, 0]));
    }

    /// <summary>Each call answers as the engine's header documents; a misspelt binding would throw.</summary>
    [Fact]
    public void TheBindingsMatchTheEngine()
    {
        using var search = new NativeEngine().Start(new QuerySettings
        {
            Requirements = new ObservableCollection<ItemRequirement>([
                new() { Kind = ItemKind.Ring, Upgrade = 2, UpgradeMatch = UpgradeMatch.AtLeast }]),
        }, workers: 1);
        search.Cancel();
        Assert.Equal(0, Native.seedfinder_gpu_configure(null, 0, 0));
        Assert.Equal(-1, Native.seedfinder_gpu_configure(null, 0, 2));
        Assert.Equal(0, Native.seedfinder_gpu_set_mode(0));
        Assert.Equal(-1, Native.seedfinder_gpu_set_mode(2));
        Assert.Equal(0, Native.seedfinder_gpu_retry());
        Assert.Equal(0, Native.seedfinder_gpu_info(out var packet, out var length));
        // In mode off the engine never probes, so it cannot have found a GPU.
        var json = Encoding.UTF8.GetString(NativeEngine.CopyAndFree(packet, length));
        Assert.Contains("\"state\"", json);
        Assert.NotEqual(GpuInfoState.Ready, GpuInfo.Parse(json).State);
        Assert.Equal(-3, Native.seedfinder_gpu_status(long.MaxValue, new long[4]));
        Assert.NotEqual(GpuState.Active, Assert.NotNull(search.ReadGpuStatus()).State);
        search.Dispose();
        // A closed session has no status to give; that is not an error either.
        Assert.Null(search.ReadGpuStatus());
    }
}
