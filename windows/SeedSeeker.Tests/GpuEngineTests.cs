using System.Collections.ObjectModel;
using System.Text;
using System.Text.RegularExpressions;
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
        Assert.Equal(new GpuInfo(GpuInfoState.Ready, GpuReason.None, "Apple M4 Pro", "metal"),
            GpuInfo.Parse("""{ "state": "ready", "reason": null, "deviceName": "Apple M4 Pro", "backend": "metal" }"""));
        Assert.Equal(new GpuInfo(GpuInfoState.Failed, GpuReason.DeviceLost, "Adreno 640", "vulkan"),
            GpuInfo.Parse("""{ "state": "failed", "reason": "deviceLost", "deviceName": "Adreno 640", "backend": "vulkan" }"""));
        Assert.Equal(GpuInfo.NotBuilt,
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
        Assert.Equal(new GpuStatus(GpuState.Active, GpuReason.None, 4096, 12), GpuStatus.FromRaw([2, 0, 4096, 12]));
        Assert.Equal(new GpuStatus(GpuState.Idle, GpuReason.LowGain), GpuStatus.FromRaw([3, 2, 0, 0]));
        Assert.Equal(new GpuStatus(GpuState.Failed, GpuReason.CrashedLastRun), GpuStatus.FromRaw([4, 24, 0, 0]));
        // A newer reason still reads as a failure; a newer state reads as off.
        Assert.Equal(new GpuStatus(GpuState.Failed, GpuReason.Unknown), GpuStatus.FromRaw([4, 99, 0, 0]));
        Assert.Equal(new GpuStatus(GpuState.Off), GpuStatus.FromRaw([6, 20, 0, 0]));
        Assert.Equal(new GpuStatus(GpuState.Off), GpuStatus.FromRaw([-1, 0, 0, 0]));
    }

    [Fact]
    public void AnEngineThatImplementsNothingIsOneWithoutGpuSupport()
    {
        IGpuEngine engine = new Bare();
        Assert.False(engine.Configure("anywhere", enabled: true));
        engine.SetMode(true); engine.Retry();
        Assert.Equal(GpuInfo.NotBuilt, engine.Info());
    }

    private sealed class Bare : IGpuEngine { }

    /// <summary>
    /// A library without the GPU calls must read as "no GPU support" rather
    /// than throw. That would also hide a misspelt binding, so as soon as the
    /// engine's header declares the calls, each one has to answer as documented.
    /// </summary>
    [Fact]
    public void TheBindingsMatchTheEngineHeader()
    {
        var root = NativeEngineLibrary.WorkspaceRoot() ?? throw new InvalidOperationException("Could not locate the workspace root.");
        var header = File.ReadAllText(Path.Combine(root, "crates", "seedfinder-ffi", "include", "seedfinder.h"));
        var declared = Regex.Matches(header, @"\bseedfinder_gpu_\w+(?=\s*\()").Select(match => match.Value).Distinct().Order().ToArray();
        var engine = new NativeGpuEngine();
        using var search = new NativeEngine().Start(new QuerySettings
        {
            Requirements = new ObservableCollection<ItemRequirement>([
                new() { Kind = ItemKind.Ring, Upgrade = 2, UpgradeMatch = UpgradeMatch.AtLeast }]),
        }, workers: 1);
        search.Cancel();
        if (declared.Length == 0)
        {
            Assert.False(engine.Configure(null, enabled: false));
            engine.SetMode(false); engine.Retry();
            Assert.Equal(GpuInfo.NotBuilt, engine.Info());
            Assert.Null(search.ReadGpuStatus());
            return;
        }
        string[] bound = ["seedfinder_gpu_configure", "seedfinder_gpu_set_mode", "seedfinder_gpu_info", "seedfinder_gpu_retry", "seedfinder_gpu_status"];
        Assert.All(bound, name => Assert.Contains(name, declared));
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
