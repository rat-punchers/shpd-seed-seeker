using Xunit;

namespace SeedSeeker.Tests;

/// <summary>
/// What the Performance section and the live tag say in every situation. The
/// wording is shared with the other platforms, so it is pinned verbatim.
/// </summary>
public sealed class GpuPresentationTests
{
    private const string DriverProblem = "Stopped after a graphics driver problem. Searches use the CPU.";
    private const string NoChip = "No supported graphics chip found.";
    private static readonly GpuInfo Ready = new(GpuInfoState.Ready, DeviceName: "Radeon RX 6600", Backend: "vulkan");
    private static readonly GpuStatus NoSearch = default;

    private static GpuPresentation View(GpuInfo info, GpuStatus status = default, bool scanning = false, bool enabled = true) =>
        GpuPresentation.Of(enabled, info, status, scanning);

    [Fact]
    public void SwitchedOffThereIsNoStatusLine()
    {
        GpuStatus[] statuses = [NoSearch, new(GpuState.Active), new(GpuState.Idle, GpuReason.LowGain), new(GpuState.Failed, GpuReason.DeviceLost)];
        Assert.All(statuses, status =>
        {
            var view = View(Ready, status, scanning: true, enabled: false);
            Assert.Equal((true, true, false), (view.RowVisible, view.SwitchEnabled, view.SwitchOn));
            Assert.Null(view.StatusLine);
            Assert.False(view.CanRetry);
            Assert.False(view.TagVisible);
        });
    }

    [Fact]
    public void BeforeTheInfoArrivesThereIsNoStatusLine()
    {
        GpuStatus[] statuses = [NoSearch, new(GpuState.Starting), new(GpuState.Active), new(GpuState.Idle, GpuReason.NoFilters)];
        Assert.All(statuses, status =>
        {
            var view = View(GpuInfo.Unknown, status, scanning: true);
            Assert.Equal((true, true, true), (view.RowVisible, view.SwitchEnabled, view.SwitchOn));
            Assert.Null(view.StatusLine);
        });
    }

    [Theory]
    [InlineData(GpuState.Off, GpuReason.None, false, "Radeon RX 6600")]
    [InlineData(GpuState.Starting, GpuReason.None, true, "Radeon RX 6600")]
    [InlineData(GpuState.Active, GpuReason.None, true, "Radeon RX 6600 · speeding up this search")]
    [InlineData(GpuState.Active, GpuReason.None, false, "Radeon RX 6600 · sped up the last search")]
    [InlineData(GpuState.Idle, GpuReason.NoFilters, true, "Radeon RX 6600 · not used for this search, because it wouldn't be faster")]
    [InlineData(GpuState.Idle, GpuReason.LowGain, true, "Radeon RX 6600 · not used for this search, because it wouldn't be faster")]
    [InlineData(GpuState.Idle, GpuReason.Unknown, true, "Radeon RX 6600 · not used for this search, because it wouldn't be faster")]
    [InlineData(GpuState.Idle, GpuReason.NoFilters, false, "Radeon RX 6600 · not used for the last search, because it wouldn't be faster")]
    [InlineData(GpuState.Idle, GpuReason.LowGain, false, "Radeon RX 6600 · not used for the last search, because it wouldn't be faster")]
    public void AWorkingGpuNamesItselfAndWhatItDid(GpuState state, GpuReason reason, bool scanning, string line)
    {
        var view = View(Ready, new(state, reason), scanning);
        Assert.Equal(line, view.StatusLine);
        Assert.Equal((true, true, true, false), (view.RowVisible, view.SwitchEnabled, view.SwitchOn, view.CanRetry));
        Assert.Equal(line.Replace("Radeon RX 6600", "Your GPU"),
            View(Ready with { DeviceName = null }, new(state, reason), scanning).StatusLine);
    }

    [Theory]
    [InlineData(GpuReason.InitFailed)]
    [InlineData(GpuReason.DeviceLost)]
    [InlineData(GpuReason.TimedOut)]
    [InlineData(GpuReason.CrashedLastRun)]
    [InlineData(GpuReason.Unknown)]
    public void ADriverProblemOffersToTryAgain(GpuReason reason)
    {
        GpuPresentation[] views = [
            // Found while searching, then still true once the search is over.
            View(Ready, new(GpuState.Failed, reason), scanning: true),
            View(Ready, new(GpuState.Failed, reason)),
            // Known before any search, and before the device has a name.
            View(new(GpuInfoState.Failed, reason)),
            View(GpuInfo.Unknown, new(GpuState.Failed, reason), scanning: true),
        ];
        Assert.All(views, view =>
        {
            Assert.Equal(DriverProblem, view.StatusLine);
            Assert.True(view.CanRetry);
            Assert.Equal((true, true, true, false), (view.RowVisible, view.SwitchEnabled, view.SwitchOn, view.TagVisible));
        });
    }

    [Fact]
    public void AFailedCheckIsFinal()
    {
        const string line = "gave different results in a check, so searches use the CPU.";
        GpuPresentation[] named = [
            View(Ready, new(GpuState.Failed, GpuReason.CheckFailed), scanning: true),
            View(Ready with { State = GpuInfoState.Failed, Reason = GpuReason.CheckFailed }),
        ];
        Assert.All(named, view =>
        {
            Assert.Equal($"Radeon RX 6600 {line}", view.StatusLine);
            Assert.False(view.CanRetry);
            Assert.True(view.SwitchEnabled);
        });
        Assert.Equal($"Your GPU {line}", View(new(GpuInfoState.Failed, GpuReason.CheckFailed)).StatusLine);
    }

    [Theory]
    [InlineData(GpuState.Starting, "Radeon RX 6600")]
    [InlineData(GpuState.Active, "Radeon RX 6600 · speeding up this search")]
    public void ASearchThatGotPastAnEarlierFailureSpeaksForItself(GpuState state, string line)
    {
        var view = View(Ready with { State = GpuInfoState.Failed, Reason = GpuReason.DeviceLost }, new(state), scanning: true);
        Assert.Equal(line, view.StatusLine);
        Assert.False(view.CanRetry);
    }

    [Theory]
    [InlineData(GpuReason.NoAdapter)]
    [InlineData(GpuReason.SoftwareOnly)]
    [InlineData(GpuReason.Unknown)]
    [InlineData(GpuReason.None)]
    public void WithoutAUsableGpuTheSwitchIsOffAndDisabled(GpuReason reason)
    {
        GpuPresentation[] views = [
            View(new(GpuInfoState.Unavailable, reason)),
            View(new(GpuInfoState.Unavailable, reason), enabled: false),
            View(GpuInfo.Unknown, new(GpuState.Unavailable, reason), scanning: true),
        ];
        Assert.All(views, view =>
        {
            Assert.Equal(NoChip, view.StatusLine);
            Assert.Equal((true, false, false), (view.RowVisible, view.SwitchEnabled, view.SwitchOn));
            Assert.False(view.CanRetry);
            Assert.False(view.TagVisible);
        });
    }

    [Fact]
    public void AnEngineWithoutGpuSupportHidesTheRow()
    {
        Assert.False(View(GpuInfo.NotBuilt).RowVisible);
        Assert.False(View(GpuInfo.Unknown, new(GpuState.Unavailable, GpuReason.NotBuilt)).RowVisible);
    }

    [Fact]
    public void TheTagShowsOnlyWhileTheGpuIsScreeningARunningSearch()
    {
        foreach (var state in Enum.GetValues<GpuState>())
            foreach (var scanning in new[] { true, false })
                Assert.Equal(state == GpuState.Active && scanning, View(Ready, new(state), scanning).TagVisible);
        Assert.Equal("Radeon RX 6600 is ruling out seeds that can't match.", View(Ready).TagLabel);
        Assert.Equal("Your GPU is ruling out seeds that can't match.", View(GpuInfo.Unknown).TagLabel);
    }
}
