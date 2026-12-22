using System.Globalization;
using Xunit;

namespace SeedSeeker.Tests;

/// <summary>The live seeds-per-second figure: how it is measured, smoothed and written.</summary>
public sealed class SearchRateTests : IDisposable
{
    private readonly CultureInfo culture = CultureInfo.CurrentCulture;
    public SearchRateTests() => CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
    public void Dispose() => CultureInfo.CurrentCulture = culture;

    [Theory]
    [InlineData(0, "—")]
    [InlineData(-5, "—")]
    [InlineData(double.NaN, "—")]
    [InlineData(double.PositiveInfinity, "—")]
    [InlineData(1, "1")]
    [InlineData(950, "950")]
    [InlineData(999.4, "999")]
    [InlineData(1_000, "1.0k")]
    [InlineData(4_600, "4.6k")]
    [InlineData(2_500_000, "2.5M")]
    [InlineData(291_000_000, "291.0M")]
    [InlineData(1_000_000_000, "1.0B")]
    [InlineData(1_240_000_000, "1.2B")]
    [InlineData(48_300_000_000, "48.3B")]
    // Just below a unit: the next one takes over instead of "1000.0k".
    [InlineData(999.9, "1.0k")]
    [InlineData(999_940, "999.9k")]
    [InlineData(999_960, "1.0M")]
    [InlineData(999_960_000, "1.0B")]
    public void ARateIsWrittenCompactly(double rate, string text) => Assert.Equal(text, SearchRate.Format(rate));

    [Fact]
    public void ARateFollowsTheCultureLikeTheFiguresBesideIt()
    {
        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("de-DE");
        // Hosts without culture data fall back to the invariant separator.
        var separator = CultureInfo.CurrentCulture.NumberFormat.NumberDecimalSeparator;
        Assert.Equal($"1{separator}2B", SearchRate.Format(1_240_000_000));
    }

    [Fact]
    public void TheFirstChangeSetsTheRateAndLaterOnesAreSmoothedIn()
    {
        var rate = new SearchRate();
        Assert.Equal(0, rate.PerSecond);
        rate.Observe(1_000, 1);
        Assert.Equal(1_000, rate.PerSecond, 6);
        rate.Observe(3_000, 2);
        Assert.Equal(0.7 * 1_000 + 0.3 * 2_000, rate.PerSecond, 6);
    }

    [Fact]
    public void ACountThatStandsStillKeepsTheRateAndIsMeasuredWhenItMoves()
    {
        var rate = new SearchRate();
        rate.Observe(1_000, 1);
        rate.Observe(1_000, 1.15);
        rate.Observe(1_000, 1.3);
        Assert.Equal(1_000, rate.PerSecond, 6);
        // 1,000 more over the two seconds since the last change, not over the
        // last poll: 500/s, where a per-poll reading would have said 1,429/s.
        rate.Observe(2_000, 3);
        Assert.Equal(0.7 * 1_000 + 0.3 * 500, rate.PerSecond, 6);
    }

    [Fact]
    public void AReopenedSessionCountsFromZeroWithoutLosingTheRate()
    {
        var rate = new SearchRate();
        rate.Observe(50_000, 1);
        rate.Reopen(1.5);
        Assert.Equal(50_000, rate.PerSecond, 6);
        rate.Observe(20_000, 2);
        Assert.Equal(0.7 * 50_000 + 0.3 * 40_000, rate.PerSecond, 6);
    }
}
