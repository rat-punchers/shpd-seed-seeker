// SPDX-License-Identifier: GPL-3.0-or-later
namespace SeedSeeker;

/// <summary>Search the options the engine offers for this sheet. Rehearse
/// category changes on a copy, so browsing never changes an in-progress edit.</summary>
internal sealed record RequirementSuggestion(string Kind, string? Item, string Label)
{
    public override string ToString() => Label;

    public static IReadOnlyList<RequirementSuggestion> Options(RequirementSheet sheet)
    {
        var result = new List<RequirementSuggestion>();
        var seen = new HashSet<string>();
        var form = sheet.Form;
        foreach (var kind in form.Kind.Options.OrderByDescending(k => k.Value == form.Kind.Value))
        {
            if (kind.Hidden) continue;
            var copy = sheet.Fork();
            if (copy.Form.Kind.Value != kind.Value) copy.Change(SheetChange.SetKind(kind.Value));
            if (copy.Form.Kind.Value != kind.Value || !copy.Form.Item.Visible) continue;
            foreach (var item in copy.Form.Item.Options)
            {
                if (item.Hidden || item.Value is { } id && !seen.Add(id)) continue;
                result.Add(new(kind.Value, item.Value, item.Label));
            }
        }
        return result;
    }

    public static RequirementSuggestion[] Filter(IReadOnlyList<RequirementSuggestion> choices, string text)
    {
        var words = text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
        return words.Length == 0 ? [] : choices
            .Where(option => words.All(word => option.Label.Contains(word, StringComparison.OrdinalIgnoreCase)))
            .OrderByDescending(option => option.Label.StartsWith(text.Trim(), StringComparison.OrdinalIgnoreCase))
            .Take(10).ToArray();
    }

    public RequirementSheet Select(RequirementSheet source)
    {
        var next = source.Fork();
        if (next.Form.Kind.Value != Kind) next.Change(SheetChange.SetKind(Kind));
        if (next.Form.Kind.Value != Kind || !next.Form.Item.Options.Any(option => option.Value == Item && !option.Hidden))
            return source;
        next.Change(SheetChange.SetItem(Item));
        return next;
    }
}
