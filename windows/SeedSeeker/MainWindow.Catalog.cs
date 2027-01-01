// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml.Controls;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private static void ConfigureCatalog(AutoSuggestBox catalog, ContentDialog dialog,
        Func<RequirementSheet> source, Action<RequirementSheet> select)
    {
        SheetForm? indexed = null;
        IReadOnlyList<RequirementSuggestion> options = [];
        RequirementSuggestion[] hits = [];
        catalog.TextChanged += (sender, args) =>
        {
            if (args.Reason != AutoSuggestionBoxTextChangeReason.UserInput) return;
            try
            {
                var sheet = source();
                if (indexed != sheet.Form)
                {
                    options = RequirementSuggestion.Options(sheet);
                    indexed = sheet.Form;
                }
                hits = RequirementSuggestion.Filter(options, sender.Text);
                sender.ItemsSource = hits.Select(option => option.Label).ToArray();
                sender.Header = hits.Length == 0 && !string.IsNullOrWhiteSpace(sender.Text)
                    ? "No matches. Try part of the item name." : null;
            }
            catch (RequirementEditorException ex)
            {
                hits = [];
                sender.ItemsSource = null;
                sender.Header = ex.Message;
            }
        };
        // Enter chooses a suggestion. Only Add or Save commits the sheet.
        catalog.GotFocus += (_, _) => dialog.DefaultButton = ContentDialogButton.None;
        catalog.LostFocus += (_, _) => dialog.DefaultButton = ContentDialogButton.Primary;
        catalog.QuerySubmitted += (sender, args) =>
        {
            var hit = args.ChosenSuggestion is string label ? hits.FirstOrDefault(h => h.Label == label) : hits.FirstOrDefault();
            if (hit is null) return;
            try
            {
                select(hit.Select(source()));
                hits = [];
                sender.ItemsSource = null;
                sender.Header = null;
                sender.Text = "";
            }
            catch (RequirementEditorException ex) { sender.Header = ex.Message; }
        };
    }
}
