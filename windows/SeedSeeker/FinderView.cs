// SPDX-License-Identifier: GPL-3.0-or-later
using System.Collections.ObjectModel;
using System.Globalization;

namespace SeedSeeker;

internal enum FinderPane { Query, Results, Scout }

/// <summary>Windows Snap layouts in effective pixels. The middle column stays
/// available while comparing a query or a scouted seed with its results.</summary>
internal readonly record struct FinderLayout(bool Query, bool Results, bool Scout)
{
    public bool ShowTabs => !(Query && Results && Scout);
    public static FinderLayout For(double width, FinderPane pane) => width switch
    {
        >= 1120 => new(true, true, true),
        >= 780 => new(pane != FinderPane.Scout, true, pane == FinderPane.Scout),
        _ => new(pane == FinderPane.Query, pane == FinderPane.Results, pane == FinderPane.Scout),
    };
}

/// <summary>Separate the view from the run. Search appends to, or resets, the
/// source. Only filter changes rebuild the view. Copy, navigation and the
/// selected trinket use the original rows, including their original numbers.</summary>
internal sealed class FinderResults
{
    private string filter = "";
    private string seedFragment = "";
    public ObservableCollection<SeedResult> Visible { get; } = [];
    public bool Filtering => filter.Length > 0;

    public void Filter(string text, IEnumerable<SeedResult> source)
    {
        filter = text.Trim();
        seedFragment = Compact(filter);
        Visible.Clear();
        foreach (var row in source) Append(row);
    }

    public void Append(SeedResult row)
    {
        if (!Filtering || Matches(row)) Visible.Add(row);
    }

    private bool Matches(SeedResult row)
    {
        if (filter[0] == '#') return row.Number.ToString(CultureInfo.InvariantCulture) == filter[1..].Trim();
        if (seedFragment.Length != 0 && Compact(row.Seed).Contains(seedFragment, StringComparison.OrdinalIgnoreCase))
            return true;
        if (row.SelectedTrinket is not { } id) return false;
        var name = ItemCatalog.Find(id)?.Name ?? id.Replace('_', ' ');
        return name.Contains(filter, StringComparison.OrdinalIgnoreCase);
    }

    private static string Compact(string value) => value.Replace("-", "").Replace(" ", "");
}

/// <summary>Session only. Keep the current seed in the list so it remains
/// available after the next successful scout, including UTC daily dates.</summary>
internal sealed class ScoutHistory
{
    private readonly List<string> recent = [];
    public IReadOnlyList<string> Entries => recent;

    public void Remember(string seed)
    {
        recent.Remove(seed);
        recent.Insert(0, seed);
        if (recent.Count > 10) recent.RemoveAt(10);
    }

    public void Clear() => recent.Clear();
}

/// <summary>Refinement describes an actual prior pool. The display cap
/// applies independently, including to the first search in a window.</summary>
internal static class FinderStatus
{
    public static string? Refinement(int kept, int previous) => previous == 0 ? null :
        $"Kept {kept:N0} of {previous:N0} previous seed{(previous == 1 ? "" : "s")}";

    public static string? Completed(string? summary, int displayed)
    {
        if (displayed < SearchLimits.ResultCap) return summary;
        var notice = $"Result limit reached ({SearchLimits.ResultCap:N0} seeds).";
        return summary is null ? notice : $"{summary} · {notice}";
    }
}
