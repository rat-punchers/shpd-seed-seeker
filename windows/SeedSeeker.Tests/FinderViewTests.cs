// SPDX-License-Identifier: GPL-3.0-or-later
using Xunit;

namespace SeedSeeker.Tests;

public sealed class FinderViewTests
{
    [Theory]
    [InlineData(560, 1)]
    [InlineData(779, 1)]
    [InlineData(780, 2)]
    [InlineData(1119, 2)]
    [InlineData(1120, 3)]
    [InlineData(1800, 3)]
    public void SnapLayoutsKeepTheRequestedPaneAndPrioritizeResults(double width, int count)
    {
        foreach (var pane in Enum.GetValues<FinderPane>())
        {
            var layout = FinderLayout.For(width, pane);
            var shown = new[] { layout.Query, layout.Results, layout.Scout };
            Assert.Equal(count, shown.Count(x => x));
            Assert.True(shown[(int)pane]);
            Assert.Equal(count < 3, layout.ShowTabs);
            if (count > 1) Assert.True(layout.Results);
        }
    }

    private static readonly SeedResult[] Source =
    [
        new("ABC-DEF-GHI", 1, "eye_of_newt"),
        new("HIJ-KLM-NOP", 2),
        new("ABC-ZZZ-ABC", 12, "dimensional_sundial"),
    ];

    [Theory]
    [InlineData("  bcd ", 1)]
    [InlineData("c-de", 1)]
    [InlineData("j k l", 2)]
    [InlineData("NeWt", 1)]
    [InlineData("sundial", 12)]
    [InlineData("#1", 1)]
    [InlineData("# 12 ", 12)]
    public void MatchesCodesAcrossGroupsAndUsesOriginalRowNumbers(string text, int expected)
    {
        var view = new FinderResults();
        view.Filter(text, Source);
        Assert.True(view.Filtering);
        Assert.Same(Source.Single(x => x.Number == expected), Assert.Single(view.Visible));
    }

    [Fact]
    public void StreamingRowsRespectTheCurrentFilterAndClearingRestoresAllRecipes()
    {
        var view = new FinderResults();
        view.Filter("abc", Source.Take(1));
        view.Append(Source[1]);
        view.Append(Source[2]);
        Assert.Equal([Source[0], Source[2]], view.Visible.ToArray());
        Assert.Equal(1, ResultNavigation.Step(view.Visible.Select(r => r.Seed).ToArray(), Source[0].Seed, 1));
        view.Filter("#99", Source);
        Assert.Empty(view.Visible);
        view.Filter(" ", Source);
        Assert.False(view.Filtering);
        Assert.Equal(Source, view.Visible.ToArray());
    }

    [Fact]
    public void RecentSeedsAreDistinctBoundedAndClearable()
    {
        var history = new ScoutHistory();
        for (var i = 1; i <= 11; i++) history.Remember($"2026-03-{i:00}");
        history.Remember("2026-03-03");
        Assert.Equal(10, history.Entries.Count);
        Assert.Equal("2026-03-03", history.Entries[0]);
        Assert.Equal("2026-03-11", history.Entries[1]);
        Assert.DoesNotContain("2026-03-01", history.Entries);
        Assert.Single(history.Entries, seed => seed == "2026-03-03");
        history.Clear();
        Assert.Empty(history.Entries);
    }

    [Fact]
    public void FirstSearchShowsOnlyTheCapNoticeWhenItFillsTheList()
    {
        var first = FinderStatus.Refinement(0, 0);
        Assert.Null(first);
        Assert.Null(FinderStatus.Completed(first, 10));
        var limit = $"Result limit reached ({SearchLimits.ResultCap:N0} seeds).";
        Assert.Equal(limit, FinderStatus.Completed(first, SearchLimits.ResultCap));

        var refined = FinderStatus.Refinement(0, 12);
        Assert.Equal("Kept 0 of 12 previous seeds", FinderStatus.Completed(refined, 0));
        Assert.Equal($"{refined} · {limit}", FinderStatus.Completed(refined, SearchLimits.ResultCap));
    }
}
