// SPDX-License-Identifier: GPL-3.0-or-later
using Xunit;

namespace SeedSeeker.Tests;

public sealed class ScoutFloorGuideTests
{
    private static readonly ScoutFloorGuide Floor = new(12, "Caves", "Crystal", [
        new("Dark gold", "Blacksmith mine", false), new("Ring of Wealth +2", "Chest", true),
    ]);

    [Fact]
    public void QueryMatchesOneItemAndCanIncludeItsFloor()
    {
        Assert.Contains("Ring of Wealth", Floor.Summary("12 CAVES ring +2", false));
        Assert.Contains("Dark gold", Floor.Summary("crystal mine", false));
        Assert.Null(Floor.Summary("1", false));
        Assert.Null(Floor.Summary("ring MINE", false));
        Assert.Null(Floor.Summary("Dark", true));
        Assert.Contains("Ring of Wealth", Floor.Summary("", true));
    }

    [Fact]
    public void EmptyFloorsStayNavigable()
    {
        var empty = new ScoutFloorGuide(5, "Sewers", "", []);
        Assert.Equal("No notable items", empty.Summary("5", false));
        Assert.Equal("No notable items", empty.Summary("sewers", false));
        Assert.Null(empty.Summary("ring", false));
        Assert.Null(empty.Summary("", true));
    }
}
