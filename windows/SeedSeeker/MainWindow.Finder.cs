// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private FinderPane activePane;
    private FinderLayout? renderedLayout;

    private void InitializeFinder()
    {
        FinderWorkspace.SizeChanged += (_, _) => ArrangeFinder();
        UpdateDailyHeading();
        FinderTabs.SelectionChanged += (_, _) =>
        {
            if (FinderTabs.SelectedItem is null || FinderToolbar.Visibility != Visibility.Visible) return;
            activePane = FinderTabs.SelectedItem == QueryTab ? FinderPane.Query :
                FinderTabs.SelectedItem == ResultsTab ? FinderPane.Results : FinderPane.Scout;
            ArrangeFinder();
        };
        // Keep commands reachable when the corresponding control is in a
        // collapsed pane. In particular Ctrl+Enter can always cancel a search.
        Shortcut(VirtualKey.Number1, () => FocusPane(FinderPane.Query));
        Shortcut(VirtualKey.Number2, () => FocusPane(FinderPane.Results));
        Shortcut(VirtualKey.Number3, () => FocusPane(FinderPane.Scout));
        Shortcut(VirtualKey.L, () => FocusPane(FinderPane.Scout), () => FocusCommunityInput(CommunityShareLink));
        Shortcut(VirtualKey.F, () => FocusPane(FinderPane.Results), () => FocusCommunityInput(CommunityFilter));
        Shortcut(VirtualKey.G, () =>
        {
            FocusPane(FinderPane.Scout);
            DispatcherQueue.TryEnqueue(OpenFloorGuide);
        });
        Shortcut(VirtualKey.O, () =>
        {
            if (ImportResultsButton.IsEnabled) _ = ImportFileAsync();
        });
        Shortcut(VirtualKey.N, () =>
        {
            ShowPane(FinderPane.Query);
            _ = EditRequirement(() => RequirementSheet.Open(query, null, offerResin: true));
        });
        // A focused requirement chip consumes Enter before a root
        // KeyboardAccelerator runs. Handle the chord on the way down.
        Root.PreviewKeyDown += (_, e) =>
        {
            if (e.Key != VirtualKey.Enter || !IsKeyDown(VirtualKey.Control) ||
                IsKeyDown(VirtualKey.Menu) || IsKeyDown(VirtualKey.Shift) ||
                dialogs.IsOpen || windowClosed || CommunityWorkspace.Visibility == Visibility.Visible) return;
            e.Handled = true;
            if (!e.KeyStatus.WasKeyDown && StartButton.IsEnabled) _ = StartOrCancelAsync();
        };
        // Empty live regions otherwise reserve a caption line above the content.
        foreach (var status in new[] { SearchStatus, ScoutStatus })
            status.RegisterPropertyChangedCallback(TextBlock.TextProperty,
                (_, _) => status.Visibility = Shown(!string.IsNullOrEmpty(status.Text)));
        InitializeResultView();
    }

    private void Shortcut(VirtualKey key, Action finder, Action? community = null)
    {
        var shortcut = new KeyboardAccelerator { Key = key, Modifiers = VirtualKeyModifiers.Control };
        shortcut.Invoked += (_, args) =>
        {
            if (windowClosed || dialogs.IsOpen) return;
            var action = CommunityWorkspace.Visibility == Visibility.Visible ? community : finder;
            if (action is null) return;
            args.Handled = true;
            action();
        };
        Root.KeyboardAccelerators.Add(shortcut);
    }

    private void ShowPane(FinderPane pane)
    {
        // SelectorBar realizes its ItemsView the first time it appears.
        // Keep the item state ready for that initial realization too.
        var tab = pane switch
        {
            FinderPane.Query => QueryTab,
            FinderPane.Results => ResultsTab,
            _ => ScoutTab,
        };
        QueryTab.IsSelected = tab == QueryTab;
        ResultsTab.IsSelected = tab == ResultsTab;
        ScoutTab.IsSelected = tab == ScoutTab;
        FinderTabs.SelectedItem = tab;
        activePane = pane;
        ArrangeFinder();
    }

    private void FocusPane(FinderPane pane)
    {
        ShowPane(pane);
        if (pane == FinderPane.Scout)
        {
            SeedInput.Focus(FocusState.Keyboard);
            SeedInput.SelectAll();
        }
        else if (pane == FinderPane.Results && results.Count > 0)
        {
            ResultFilter.Focus(FocusState.Keyboard);
            ResultFilter.SelectAll();
        }
        else if (pane == FinderPane.Results)
            (searchRunning ? (CompactCancel.Visibility == Visibility.Visible ? CompactCancel : StartButton) : ImportResultsButton).Focus(FocusState.Keyboard);
        else
            (PresetPicker.IsEnabled ? (Control)PresetPicker : StartButton).Focus(FocusState.Keyboard);
    }

    private void ArrangeFinder()
    {
        if (FinderWorkspace.ActualWidth <= 0) return;
        var layout = FinderLayout.For(FinderWorkspace.ActualWidth, activePane);
        if (renderedLayout == layout) return;
        CancelDrag();
        renderedLayout = layout;
        FinderToolbar.Visibility = Shown(layout.ShowTabs);
        CompactCancel.Visibility = Shown(!layout.Query && searchRunning);
        QueryPane.Visibility = Shown(layout.Query);
        ContentIsland.Visibility = Shown(layout.Results || layout.Scout);
        ResultsPane.Visibility = Shown(layout.Results);
        ScoutPane.Visibility = Shown(layout.Scout);
        PaneDivider.Visibility = Shown(layout.Results && layout.Scout);
        // Keep the complete controls alive across transitions, including
        // scroll positions, selection, the active map and pending edits.
        QueryColumn.Width = Track(layout.Query, layout.ShowTabs ? 1 : 1.08);
        ContentColumn.Width = Track(layout.Results || layout.Scout, layout.ShowTabs ? 1 : 2);
        ResultsColumn.Width = Track(layout.Results, 1);
        ScoutColumn.Width = Track(layout.Scout, 1.1);
    }

    private static GridLength Track(bool visible, double weight) =>
        visible ? new GridLength(weight, GridUnitType.Star) : new GridLength(0);

    private static Visibility Shown(bool visible) => visible ? Visibility.Visible : Visibility.Collapsed;
}
