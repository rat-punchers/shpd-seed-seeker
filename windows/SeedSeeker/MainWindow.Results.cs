// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private readonly FinderResults resultView = new();
    private bool restoringSelection;

    private void InitializeResultView()
    {
        ResultsList.ItemsSource = resultView.Visible;
        ResultFilter.TextChanged += (_, _) => FilterResults();
        foreach (var preset in BuiltInPresets.All)
            StarterCards.Children.Add(PresetCard(preset));
        RenderResults();
    }

    private Button PresetCard(QueryPreset preset)
    {
        var row = new Grid { ColumnSpacing = 12 };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition());
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var lead = preset.Query.Requirements.Select(r => r.Item).OfType<CatalogItem>().FirstOrDefault();
        if (lead is not null) row.Children.Add(new SpriteView
        {
            SpriteIndex = lead.SpriteIndex, TypeIconIndex = lead.TypeIconIndex ?? -1, SpriteSize = 32,
            VerticalAlignment = VerticalAlignment.Center,
        });
        var details = new StackPanel { Spacing = 2 };
        var summary = ScopeSummary(preset.Query);
        details.Children.Add(new TextBlock
        {
            Text = preset.Name, Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"],
            TextWrapping = TextWrapping.Wrap,
        });
        details.Children.Add(new TextBlock { Text = summary, Style = (Style)Application.Current.Resources["Caption"] });
        Grid.SetColumn(details, 1);
        row.Children.Add(details);
        var arrow = new FontIcon { Glyph = "\uE76C", FontSize = 12, VerticalAlignment = VerticalAlignment.Center };
        Grid.SetColumn(arrow, 2);
        row.Children.Add(arrow);
        var button = new Button { Style = (Style)Application.Current.Resources["CardButton"], Content = row };
        AutomationProperties.SetName(button, $"Load {preset.Name}. {summary}");
        button.Click += (_, _) =>
        {
            if (searchRunning || query.HasRequirements) return;
            // The same preset can be selected again after removing its last chip.
            PresetPicker.SelectedIndex = -1;
            PresetPicker.SelectedItem = preset;
            ShowPane(FinderPane.Query);
            StartButton.Focus(FocusState.Programmatic);
        };
        return button;
    }

    private static string ScopeSummary(QuerySettings settings)
    {
        var count = settings.SlotCount;
        return $"{count} requirement{(count == 1 ? "" : "s")} · Floor {settings.MaximumDepth} limit";
    }

    private void FilterResults()
    {
        restoringSelection = true;
        try
        {
            resultView.Filter(ResultFilter.Text, results);
            ResultsList.SelectedItem = resultView.Visible.FirstOrDefault(row => row.Seed == scoutedSeed);
        }
        finally { restoringSelection = false; }
        RenderResults();
        UpdateResultNav();
    }

    private void ResetResultView()
    {
        results.Clear();
        ResultFilter.Text = "";
        resultView.Filter("", results);
        UpdateResultNav();
        RenderResults();
    }

    private void RenderResults()
    {
        var hasResults = results.Count > 0;
        var showStarters = !hasResults && !searchRunning && !query.HasRequirements;
        var ready = !hasResults && !searchRunning && query.HasRequirements;
        ResultFilter.Visibility = Shown(hasResults);
        ResultsList.Visibility = Shown(hasResults && resultView.Visible.Count > 0);
        NoFilterResults.Visibility = Shown(hasResults && resultView.Visible.Count == 0);
        ResultsCount.Visibility = Shown(hasResults);
        ResultsCount.Text = resultView.Filtering ? $"{resultView.Visible.Count} / {results.Count}" : $"{results.Count:N0}";
        StarterScroll.Visibility = Shown(showStarters);
        QueryPreview.Visibility = Shown(ready);
        if (ready) PreviewSummary.Text = ScopeSummary(query);
        if (!searchRunning) ScanMetrics.Visibility = Visibility.Collapsed;
        ScanProgress.Visibility = Shown(searchRunning);
        ScanProgress.IsIndeterminate = searchRunning;
        WaitingForSeed.Visibility = Shown(!hasResults && searchRunning);
        CompactCancel.Visibility = Shown(searchRunning && QueryPane.Visibility == Visibility.Collapsed);
        UpdateTransferButtons();
    }

    private void ResultFilter_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Escape && ResultFilter.Text.Length > 0)
        {
            ResultFilter.Text = "";
            e.Handled = true;
        }
        else if (e.Key == VirtualKey.Enter && !IsKeyDown(VirtualKey.Control) && resultView.Visible.Count > 0)
        {
            SelectResult(0);
            if (ResultsPane.Visibility == Visibility.Visible) ResultsList.Focus(FocusState.Keyboard);
            e.Handled = true;
        }
    }

    private void SelectResult(int index)
    {
        var row = resultView.Visible[index];
        restoringSelection = true;
        try { ResultsList.SelectedItem = row; }
        finally { restoringSelection = false; }
        ResultsList.ScrollIntoView(row);
        OpenResult(row);
    }

    private void OpenResult(SeedResult row)
    {
        SeedInput.Text = row.Seed;
        ShowPane(FinderPane.Scout);
        _ = ScoutSeed(row.Seed);
    }

    private void ResultsList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        // In a single pane, arrows move the selection without taking the
        // list away. Invoking a row with the mouse or Enter opens Scout.
        if (restoringSelection || renderedLayout is { ShowTabs: true, Query: false, Scout: false }
            || ResultsPane.Visibility == Visibility.Collapsed) return;
        if (ResultsList.SelectedItem is SeedResult row) OpenResult(row);
    }

    private void ResultsList_ItemClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is not SeedResult row) return;
        if (renderedLayout is { Query: false, Scout: false } || ReferenceEquals(ResultsList.SelectedItem, row))
            OpenResult(row);
    }

    private void ResultsList_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (ResultsList.SelectedItem is not SeedResult row) return;
        if (e.Key == VirtualKey.C && IsKeyDown(VirtualKey.Control))
        {
            Copy(row.Seed);
            e.Handled = true;
        }
    }

    private void ClearFilter_Click(object sender, RoutedEventArgs e)
    {
        ResultFilter.Text = "";
        ResultFilter.Focus(FocusState.Programmatic);
    }

    private void ReviewQuery_Click(object sender, RoutedEventArgs e) => FocusPane(FinderPane.Query);
}
