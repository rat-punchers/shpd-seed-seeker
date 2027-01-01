// SPDX-License-Identifier: GPL-3.0-or-later
namespace SeedSeeker;

/// <summary>Search the displayed manifest only, retaining empty floors and exact floor numbers.</summary>
internal sealed record ScoutFloorGuide(int Depth, string Region, string Feature, IReadOnlyList<ScoutFloorGuide.Entry> Items)
{
    public static string RegionName(int depth) => depth switch
    {
        <= 5 => "Sewers", <= 10 => "Prison", <= 15 => "Caves", <= 20 => "Dwarven City", _ => "Demon Halls",
    };

    public static string QuestLabel(ScoutWorld world, int depth, IReadOnlyList<MapBranch>? branches = null)
    {
        var quest = world.Quests.FirstOrDefault(q => q.Depth == depth);
        if (quest is null) return "";
        // Imp Vault already names the whole quest. Blacksmith Mine still needs its variant.
        if (quest.Variant == QuestVariant.Vault && branches?.Any(area => area.Kind == "imp_vault") == true) return "";
        return ScoutQuests.VariantLabel(quest.Variant);
    }

    public static string Heading(ScoutWorld world, int depth, IReadOnlyList<MapBranch>? branches = null)
    {
        var feeling = world.FloorFeelings?.FirstOrDefault(f => f.Depth == depth)?.Feeling ?? FloorFeeling.None;
        var labels = new[] { RegionName(depth), feeling == FloorFeeling.None ? "" : $"{feeling} floor",
            QuestLabel(world, depth, branches) };
        return string.Join(" · ", labels.Where(label => label.Length != 0));
    }

    internal sealed record Entry(string Name, string Source, bool Matched)
    {
        public static Entry From(ScoutItem item, bool matched)
        {
            var upgrade = item.DisplayedUpgrade == 0 ? "" : $" {item.DisplayedUpgrade:+0;-0}";
            var source = Labels.Source(item.Source) + (item.Secret ? " · Secret" : "");
            return new(item.Item.Name + upgrade, source, matched);
        }
    }

    public string? Summary(string query, bool matchedOnly)
    {
        var words = query.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
        var title = $"Floor {Depth} {Region} {Feature}";
        var terms = new List<string>();
        foreach (var word in words)
        {
            if (word.All(char.IsAsciiDigit))
            {
                if (!int.TryParse(word, out var number) || number != Depth) return null;
            }
            else if (!title.Contains(word, StringComparison.OrdinalIgnoreCase)) terms.Add(word);
        }
        var relevant = Items.Where(item => !matchedOnly || item.Matched)
            .Where(item => terms.All(term => item.Name.Contains(term, StringComparison.OrdinalIgnoreCase)
                || item.Source.Contains(term, StringComparison.OrdinalIgnoreCase)))
            .OrderByDescending(item => item.Matched).ToArray();
        if (relevant.Length == 0 && (matchedOnly || terms.Count > 0)) return null;
        if (relevant.Length > 0 && (matchedOnly || terms.Count > 0 || relevant[0].Matched))
        {
            var first = relevant[0];
            var more = relevant.Length > 1 && (terms.Count > 0 || matchedOnly) ? $" · +{relevant.Length - 1} more" : "";
            return $"{first.Name} · {first.Source}{more}";
        }
        return Feature.Length > 0 ? Feature : Items.Count switch
        {
            0 => "No notable items",
            1 => "1 item",
            _ => $"{Items.Count} items",
        };
    }
}
