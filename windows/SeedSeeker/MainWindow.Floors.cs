// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Windows.System;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private IReadOnlyList<(ScoutGroup Group, ScoutFloorGuide Guide)> floorGuide = [];

    private void Floors_Click(object sender, RoutedEventArgs e) => OpenFloorGuide();

    private void OpenFloorGuide()
    {
        if (scoutLoading || floorGuide.Count == 0 || !FloorsButton.IsLoaded) return;
        var source = floorGuide;
        var search = new TextBox { PlaceholderText = "Floor, region, quest or item" };
        AutomationProperties.SetName(search, "Find a floor or item");
        var toggle = new CheckBox { Content = "Matched items", Visibility =
            source.Any(item => item.Guide.Items.Any(row => row.Matched)) ? Visibility.Visible : Visibility.Collapsed };
        var summary = new TextBlock { VerticalAlignment = VerticalAlignment.Center, Opacity = .75, FontSize = 12 };
        AutomationProperties.SetLiveSetting(summary, AutomationLiveSetting.Polite);
        var floors = new ListView
        {
            SelectionMode = ListViewSelectionMode.None, IsItemClickEnabled = true,
            MaxHeight = Math.Min(320, Math.Max(120, Root.ActualHeight - 300)),
        };
        AutomationProperties.SetName(floors, "Floors");
        var panel = new StackPanel
        {
            Width = 322, Spacing = 8,
            Children =
            {
                new TextBlock { Text = "Jump to floor", FontWeight = FontWeights.SemiBold, FontSize = 16 },
                search,
                new StackPanel { Orientation = Orientation.Horizontal, Spacing = 14, Children = { summary, toggle } },
                floors,
            },
        };
        var flyout = new Flyout { Content = panel };
        void Jump(ScoutGroup group)
        {
            // Let the flyout finish restoring focus before moving the list.
            flyout.Closed += (_, _) =>
            {
                if (scoutLoading || source != floorGuide || windowClosed) return;
                scoutAnchor = null;
                if (group.Header is FrameworkElement { IsLoaded: true } header)
                {
                    header.StartBringIntoView(new BringIntoViewOptions
                    {
                        VerticalAlignmentRatio = 0, VerticalOffset = 6, AnimationDesired = false,
                    });
                }
                else ScoutList.ScrollIntoView(group[0], ScrollIntoViewAlignment.Leading);
            };
            flyout.Hide();
        }
        void Filter()
        {
            floors.Items.Clear();
            foreach (var (group, guide) in source)
            {
                if (guide.Summary(search.Text, toggle.IsChecked == true) is not { } line) continue;
                var row = new StackPanel { Tag = group, Spacing = 2, Padding = new Thickness(0, 5, 0, 5) };
                var heading = $"Floor {group.Depth} · {group.Region}";
                row.Children.Add(new TextBlock { Text = heading, FontWeight = FontWeights.SemiBold });
                row.Children.Add(new TextBlock { Text = line, FontSize = 12, Opacity = .78, TextWrapping = TextWrapping.Wrap });
                AutomationProperties.SetName(row, $"{heading}, {line}");
                floors.Items.Add(row);
            }
            summary.Text = floors.Items.Count switch
            {
                0 => "No matching floors",
                1 => "1 floor",
                var count => $"{count} floors",
            };
        }
        floors.ItemClick += (_, args) => Jump((ScoutGroup)((FrameworkElement)args.ClickedItem).Tag);
        search.TextChanged += (_, _) => Filter();
        search.KeyDown += (_, args) =>
        {
            if (args.Key != VirtualKey.Enter || floors.Items.Count == 0) return;
            args.Handled = true;
            Jump((ScoutGroup)((FrameworkElement)floors.Items[0]).Tag);
        };
        toggle.Click += (_, _) => Filter();
        flyout.Opened += (_, _) => search.Focus(FocusState.Programmatic);
        Filter();
        flyout.ShowAt(FloorsButton);
    }

    private void ChooseFloor_Click(object sender, RoutedEventArgs e)
    {
        var menu = new MenuFlyout();
        foreach (var region in FloorLimits.Options.GroupBy(ScoutFloorGuide.RegionName))
        {
            var section = new MenuFlyoutSubItem { Text = $"{region.Key}  ·  {region.First()}–{region.Last()}" };
            foreach (var depth in region)
            {
                var item = new MenuFlyoutItem { Text = $"Through floor {depth}" };
                if (depth == query.MaximumDepth) item.Icon = new FontIcon { Glyph = "\uE73E" };
                item.Click += (_, _) => FloorSlider.Value = FloorLimits.IndexOf(depth);
                section.Items.Add(item);
            }
            menu.Items.Add(section);
        }
        menu.ShowAt((Button)sender);
    }

    private void WorkerHalf_Click(object sender, RoutedEventArgs e) =>
        WorkerSlider.Value = NetworkPresentation.Half(WorkerPreference.Ceiling);

    private void WorkerAll_Click(object sender, RoutedEventArgs e) => WorkerSlider.Value = WorkerPreference.Ceiling;
}
