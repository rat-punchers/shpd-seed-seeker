// SPDX-License-Identifier: GPL-3.0-or-later
using Xunit;

namespace SeedSeeker.Tests;

public sealed class ScoutFloorGuideTests
{
    private static readonly ScoutFloorGuide Floor = new(12, "Caves", "Crystal", [
        new("Dark gold", "Blacksmith mine", false), new("Ring of Wealth +2", "Chest", true),
    ]);

    [Fact]
    public void VaultAppearsOnceAndBlacksmithKeepsItsVariant()
    {
        var world = new ScoutWorld("AAA-AAA-AAA",
            [new(QuestGiver.Imp, QuestVariant.Vault, 18), new(QuestGiver.Blacksmith, QuestVariant.Crystal, 13)],
            [], RingGems.Unshuffled, FloorFeelings: [new(18, FloorFeeling.Dark)]);
        Assert.Equal("Dwarven City · Dark floor · Vault", ScoutFloorGuide.Heading(world, 18));
        Assert.Equal("Dwarven City · Dark floor", ScoutFloorGuide.Heading(world, 18, [new(18, 2, "imp_vault", 7)]));
        Assert.Equal("Caves · Crystal Spire", ScoutFloorGuide.Heading(world, 13, [new(13, 1, "blacksmith_mine", 12)]));
        Assert.Equal("Sewers", ScoutFloorGuide.Heading(world, 1));
        Assert.Equal("Vault", ScoutFloorGuide.QuestLabel(world, 18));
    }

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
