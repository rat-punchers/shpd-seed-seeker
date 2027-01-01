// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Automation;

namespace SeedSeeker;

internal static partial class EnvironmentsDialog
{
    private static SelectorBar RoleSelector(NetworkRole initial)
    {
        var tabs = new SelectorBar { HorizontalAlignment = HorizontalAlignment.Stretch };
        foreach (var (role, glyph) in new[]
        {
            (NetworkRole.Host, "\uE770"), (NetworkRole.Connect, "\uE71B"), (NetworkRole.Help, "\uE716"),
        })
        {
            var item = new SelectorBarItem
            {
                Text = role.ToString(), Tag = role, Icon = new FontIcon { Glyph = glyph },
                IsSelected = role == initial,
            };
            tabs.Items.Add(item);
        }
        tabs.SelectedItem = tabs.Items[(int)initial];
        AutomationProperties.SetName(tabs, "Network role");
        return tabs;
    }

    private static Grid Totals(out TextBlock rate, out TextBlock tested, out TextBlock matches)
    {
        var grid = new Grid { ColumnSpacing = 6 };
        TextBlock Metric(string title)
        {
            var value = Heading("");
            value.FontSize = 16;
            var tile = Card(new StackPanel { Spacing = 4, Children = { Caption(title), value } });
            tile.Padding = new Thickness(10);
            Grid.SetColumn(tile, grid.ColumnDefinitions.Count);
            grid.ColumnDefinitions.Add(new ColumnDefinition());
            grid.Children.Add(tile);
            return value;
        }
        rate = Metric("Seeds/s");
        tested = Metric("Tested");
        matches = Metric("Matches");
        return grid;
    }
}
