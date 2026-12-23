using System.Collections.Concurrent;
using Xunit;

namespace SeedSeeker.Tests;

/// <summary>
/// The window's GPU logic against a scripted engine: when it may be asked, in
/// which order, what a search leaves behind, and the one-time note.
/// </summary>
public sealed class GpuControllerTests : IDisposable
{
    private static readonly GpuInfo Ready = new(GpuInfoState.Ready, DeviceName: "Arc A770");
    private static readonly GpuStatus Active = new(GpuState.Active);
    private static readonly GpuStatus Starting = new(GpuState.Starting);
    private static readonly GpuStatus Lost = new(GpuState.Failed, GpuReason.DeviceLost);

    private readonly string directory =
        Path.Combine(Path.GetTempPath(), $"seedseeker-gpu-{Guid.NewGuid():N}");
    private string Store => Path.Combine(directory, "gpu.json");
    private readonly FakeGpu engine = new();

    public void Dispose() { engine.Probe.Set(); try { Directory.Delete(directory, recursive: true); } catch { } }

    private sealed class FakeGpu : IGpuEngine
    {
        private readonly ConcurrentQueue<string> log = new();
        public string[] Calls => log.ToArray();
        /// <summary>Unset while a probe is meant to be taking its time.</summary>
        public readonly ManualResetEventSlim Probe = new(true);
        public volatile GpuInfo Answer = Ready;
        public string? StateDirectory;
        public void Configure(string? stateDirectory, bool enabled)
        {
            // The engine expects the directory to exist.
            Assert.True(stateDirectory is null || Directory.Exists(stateDirectory));
            StateDirectory = stateDirectory; log.Enqueue($"configure {enabled}");
        }
        public void SetMode(bool enabled) => log.Enqueue($"mode {enabled}");
        public GpuInfo Info() { log.Enqueue("info"); Probe.Wait(); return Answer; }
        public void Retry() => log.Enqueue("retry");
    }

    private GpuController Launch() => new(engine, Store);

    /// <summary>A controller whose first search is scanning, with the GPU info already in.</summary>
    private async Task<GpuController> Scanning()
    {
        var gpu = Launch();
        await gpu.SearchStarted();
        gpu.ScanStarted();
        return gpu;
    }

    private static void Observe(GpuController gpu, GpuStatus? status, double seconds = 0, bool inFront = true) =>
        gpu.Observe(status, TimeSpan.FromSeconds(seconds), inFront);

    private static void Eventually(Func<bool> condition) => Assert.True(SpinWait.SpinUntil(condition, TimeSpan.FromSeconds(10)));

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void LaunchConfiguresTheSavedModeWithoutAskingAboutTheGpu(bool enabled)
    {
        if (!enabled) new GpuPreference(Enabled: false).Save(Store);
        var gpu = Launch();
        Assert.Equal([$"configure {enabled}"], engine.Calls);
        Assert.Equal(directory, engine.StateDirectory);
        Assert.Equal((true, true, enabled), (gpu.Presentation.RowVisible, gpu.Presentation.SwitchEnabled, gpu.Presentation.SwitchOn));
        Assert.Null(gpu.Presentation.StatusLine);
    }

    [Fact]
    public void LaunchDoesWithoutACrashMarkerWhenItsDirectoryCannotExist()
    {
        Directory.CreateDirectory(directory);
        File.WriteAllText(Store, "{}");
        _ = new GpuController(engine, Path.Combine(Store, "nested", "gpu.json"));
        Assert.Null(engine.StateDirectory);
        Assert.Equal(["configure True"], engine.Calls);
    }

    [Fact]
    public async Task AnEngineBuiltWithoutGpuSupportHidesTheRowAndSavesNothing()
    {
        engine.Answer = new(GpuInfoState.Unavailable, GpuReason.NotBuilt);
        var gpu = Launch();
        await gpu.SearchStarted();
        Assert.False(gpu.Presentation.RowVisible);
        await gpu.SetEnabled(false);
        Assert.False(gpu.Presentation.RowVisible);
        Assert.False(File.Exists(Store));
    }

    [Fact]
    public async Task TheFirstSearchLoadsTheInfoAndLaterOnesReuseIt()
    {
        var gpu = Launch();
        await gpu.SearchStarted();
        Assert.Equal("Arc A770", gpu.Presentation.StatusLine);
        await gpu.SearchStarted();
        Assert.Equal(["configure True", "info"], engine.Calls);
    }

    [Fact]
    public async Task SwitchingOnSetsTheModeBeforeAskingAboutTheGpu()
    {
        new GpuPreference(Enabled: false).Save(Store);
        var gpu = Launch();
        await gpu.SetEnabled(true);
        Assert.Equal(["configure False", "mode True", "info"], engine.Calls);
        Assert.Equal("Arc A770", gpu.Presentation.StatusLine);
        Assert.Equal(new GpuPreference(Enabled: true, IntroSeen: true), GpuPreference.Load(Store));
    }

    [Fact]
    public async Task SwitchingOffIsSavedAndInterruptsASlowProbe()
    {
        engine.Probe.Reset();
        var gpu = Launch();
        var search = gpu.SearchStarted();
        Eventually(() => engine.Calls.Contains("info"));
        var off = gpu.SetEnabled(false);
        // The probe is still blocked, and the engine hears about it regardless.
        Eventually(() => engine.Calls.Contains("mode False"));
        Assert.False(gpu.Presentation.SwitchOn);
        engine.Probe.Set();
        await Task.WhenAll(search, off);
        Assert.Equal(new GpuPreference(Enabled: false, IntroSeen: true), GpuPreference.Load(Store));
        Assert.Null(gpu.Presentation.StatusLine);
    }

    [Fact]
    public async Task QuickChangesReachTheEngineInOrder()
    {
        var gpu = Launch();
        var changes = Enumerable.Range(0, 20).Select(i => gpu.SetEnabled(i % 2 != 0)).ToArray();
        await Task.WhenAll(changes);
        Assert.Equal(Enumerable.Range(0, 20).Select(i => $"mode {i % 2 != 0}"), engine.Calls.Where(call => call.StartsWith("mode")));
        // Whatever was asked in between, the last question follows the last change.
        Assert.Equal("info", engine.Calls.Last());
        Assert.True(gpu.Presentation.SwitchOn);
    }

    [Fact]
    public async Task AnUnavailableGpuShowsTheSwitchOffWithoutSavingThat()
    {
        engine.Answer = new(GpuInfoState.Unavailable, GpuReason.NoAdapter);
        new GpuPreference(Enabled: true, IntroSeen: false).Save(Store);
        var gpu = Launch();
        await gpu.SearchStarted();
        Assert.Equal((false, false), (gpu.Presentation.SwitchEnabled, gpu.Presentation.SwitchOn));
        // What a switch redrawn as off would report, were it not guarded.
        await gpu.SetEnabled(false);
        Assert.Equal(new GpuPreference(Enabled: true, IntroSeen: false), GpuPreference.Load(Store));
        Assert.DoesNotContain("mode False", engine.Calls);
    }

    [Fact]
    public async Task AnUnknownAnswerDoesNotReplaceAKnownOne()
    {
        var gpu = Launch();
        await gpu.SearchStarted();
        engine.Answer = GpuInfo.Unknown;
        await gpu.SetEnabled(false);
        await gpu.SetEnabled(true);
        Assert.Equal("Arc A770", gpu.Presentation.StatusLine);
    }

    [Fact]
    public async Task ASearchLeavesItsStatusBehindUntilTheNextOne()
    {
        var gpu = await Scanning();
        Observe(gpu, Starting);
        Assert.Equal("Arc A770", gpu.Presentation.StatusLine);
        Observe(gpu, Active);
        Assert.True(gpu.Presentation.TagVisible);
        Assert.Equal("Arc A770 · speeding up this search", gpu.Presentation.StatusLine);
        // An unreadable status changes nothing.
        Observe(gpu, null);
        Assert.True(gpu.Presentation.TagVisible);
        gpu.ScanEnded();
        Assert.False(gpu.Presentation.TagVisible);
        Assert.Equal("Arc A770 · sped up the last search", gpu.Presentation.StatusLine);
        await gpu.SearchStarted();
        Assert.Equal("Arc A770", gpu.Presentation.StatusLine);
    }

    [Fact]
    public async Task ClearingOrImportingResultsForgetsTheStatus()
    {
        var gpu = await Scanning();
        Observe(gpu, new(GpuState.Idle, GpuReason.LowGain));
        gpu.ScanEnded();
        gpu.Reset();
        Assert.Equal("Arc A770", gpu.Presentation.StatusLine);
    }

    [Fact]
    public async Task AReopenedSessionDoesNotBlinkWhileItStarts()
    {
        var gpu = await Scanning();
        Observe(gpu, Active);
        gpu.ScanReopened();
        Observe(gpu, Starting);
        Assert.True(gpu.Presentation.TagVisible);
        Observe(gpu, Active);
        // Only the start of the new session is ignored: this one is news.
        Observe(gpu, Starting);
        Assert.False(gpu.Presentation.TagVisible);
    }

    [Fact]
    public async Task OnlyAChangeOfStateOrReasonRedraws()
    {
        var gpu = await Scanning();
        var redraws = 0;
        gpu.Changed += () => redraws++;
        Observe(gpu, new(GpuState.Active, GpuReason.None), 0);
        Observe(gpu, new(GpuState.Active, GpuReason.None), 0.15);
        Observe(gpu, null, 0.3);
        Assert.Equal(1, redraws);
    }

    [Fact]
    public async Task AFailureOutlivesItsResultsUntilTryAgain()
    {
        var gpu = await Scanning();
        engine.Answer = new(GpuInfoState.Failed, GpuReason.DeviceLost);
        Observe(gpu, Lost);
        Assert.True(gpu.Presentation.CanRetry);
        Eventually(() => engine.Calls.Count(call => call == "info") == 2);
        gpu.ScanEnded(); gpu.Reset();
        Eventually(() => gpu.Presentation.CanRetry);

        engine.Answer = Ready;
        await gpu.Retry();
        Assert.Equal(["retry", "info"], engine.Calls.TakeLast(2));
        Assert.Equal("Arc A770", gpu.Presentation.StatusLine);
        Assert.False(gpu.Presentation.CanRetry);
    }

    [Fact]
    public async Task TryAgainDuringASearchDropsTheFailureItsSessionKeepsRepeating()
    {
        var gpu = await Scanning();
        engine.Answer = new(GpuInfoState.Failed, GpuReason.DeviceLost);
        Observe(gpu, Lost);
        Eventually(() => engine.Calls.Count(call => call == "info") == 2);
        engine.Answer = Ready;
        engine.Probe.Reset();
        var retry = gpu.Retry();
        Observe(gpu, Lost);
        Assert.Null(gpu.Presentation.StatusLine);
        engine.Probe.Set();
        await retry;
        Assert.Equal("Arc A770", gpu.Presentation.StatusLine);
        // The running session repeats its failure until it closes, and the
        // line about the last search does not bring it back either.
        Observe(gpu, Lost);
        Assert.Equal("Arc A770", gpu.Presentation.StatusLine);
        gpu.ScanEnded();
        Assert.False(gpu.Presentation.CanRetry);
        // A new session failing the same way is news.
        await gpu.SearchStarted(); gpu.ScanStarted();
        Observe(gpu, Lost);
        Assert.True(gpu.Presentation.CanRetry);
        await gpu.Retry();
        gpu.ScanReopened();
        Observe(gpu, Lost);
        Assert.True(gpu.Presentation.CanRetry);
    }

    // ---- the first-use note -------------------------------------------------

    [Fact]
    public async Task TheNoteAppearsOnceAfterTwoSecondsOfSpeedUp()
    {
        var gpu = await Scanning();
        Observe(gpu, Starting, 0);
        Observe(gpu, Active, 5);
        Observe(gpu, Active, 6.9);
        Assert.False(gpu.NoteVisible);
        Assert.False(GpuPreference.Load(Store).IntroSeen);
        var redraws = 0;
        gpu.Changed += () => redraws++;
        Observe(gpu, Active, 7);
        Assert.True(gpu.NoteVisible);
        Assert.Equal(1, redraws);
        // Seen is saved at once, and does not hide the note it was saved for.
        Assert.Equal(new GpuPreference(Enabled: true, IntroSeen: true), GpuPreference.Load(Store));
        Observe(gpu, Active, 7.15);
        Assert.True(gpu.NoteVisible);
        // Neither does the end of the search, which may come before anyone has read it.
        gpu.ScanEnded();
        Assert.True(gpu.NoteVisible);
        gpu.DismissNote();
        Assert.False(gpu.NoteVisible);

        await gpu.SearchStarted(); gpu.ScanStarted();
        Observe(gpu, Active, 0); Observe(gpu, Active, 10);
        Assert.False(gpu.NoteVisible);
        // Nor on the next launch.
        gpu = await Scanning();
        Observe(gpu, Active, 0); Observe(gpu, Active, 10);
        Assert.False(gpu.NoteVisible);
    }

    [Theory]
    [InlineData(GpuState.Starting, true)]
    [InlineData(GpuState.Idle, true)]
    [InlineData(GpuState.Failed, true)]
    [InlineData(GpuState.Off, true)]
    // The window went behind another one.
    [InlineData(GpuState.Active, false)]
    public async Task AnInterruptionStartsTheTwoSecondsOver(GpuState state, bool inFront)
    {
        var gpu = await Scanning();
        Observe(gpu, Active, 0);
        Observe(gpu, Active, 1.9);
        Observe(gpu, new(state), 2, inFront);
        Observe(gpu, Active, 2.1);
        Observe(gpu, Active, 4);
        Assert.False(gpu.NoteVisible);
        Observe(gpu, Active, 4.1);
        Assert.True(gpu.NoteVisible);
    }

    [Fact]
    public async Task TheWaitDoesNotCarryOverToAnotherSearch()
    {
        var gpu = await Scanning();
        Observe(gpu, Active, 0); Observe(gpu, Active, 1.9);
        gpu.ScanEnded();
        await gpu.SearchStarted(); gpu.ScanStarted();
        Observe(gpu, Active, 2.5);
        Assert.False(gpu.NoteVisible);
    }

    [Theory]
    [InlineData(GpuState.Off)]
    [InlineData(GpuState.Starting)]
    [InlineData(GpuState.Idle)]
    [InlineData(GpuState.Failed)]
    [InlineData(GpuState.Unavailable)]
    public async Task TheNoteNeverAppearsForAGpuThatIsNotSpeedingUpTheSearch(GpuState state)
    {
        var gpu = await Scanning();
        for (var second = 0; second < 10; second++) Observe(gpu, new(state), second);
        Assert.False(gpu.NoteVisible);
        Assert.False(GpuPreference.Load(Store).IntroSeen);
    }

    [Fact]
    public async Task ANewSearchClearedResultsOrTheSwitchTakeTheNoteAway()
    {
        Func<GpuController, Task>[] endings = [
            gpu => gpu.SearchStarted(),
            gpu => { gpu.Reset(); return Task.CompletedTask; },
            gpu => gpu.SetEnabled(false),
        ];
        foreach (var end in endings)
        {
            new GpuPreference().Save(Store);
            var gpu = await Scanning();
            Observe(gpu, Active, 0); Observe(gpu, Active, 2);
            Assert.True(gpu.NoteVisible);
            await end(gpu);
            Assert.False(gpu.NoteVisible);
        }
    }

    [Fact]
    public async Task UsingTheSwitchFirstMeansTheNoteIsNotNeeded()
    {
        var gpu = await Scanning();
        await gpu.SetEnabled(false);
        await gpu.SetEnabled(true);
        Observe(gpu, Active, 0); Observe(gpu, Active, 3);
        Assert.False(gpu.NoteVisible);
        Assert.True(gpu.Presentation.TagVisible);
    }
}
