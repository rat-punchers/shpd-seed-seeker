// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private readonly ScoutHistory history = new();
    private int seedCopyGeneration;

    private void RememberScout(string seed)
    {
        history.Remember(seed);
        RecentButton.Visibility = Visibility.Visible;
    }

    private void Recent_Click(object sender, RoutedEventArgs e)
    {
        var menu = new MenuFlyout();
        foreach (var seed in history.Entries)
        {
            var item = new MenuFlyoutItem
            {
                Text = seed,
                Icon = new FontIcon { Glyph = seed == renderedSeed ? "\uE73E" : seed.Length == 10 ? "\uE787" : "\uE81C" },
            };
            AutomationProperties.SetName(item, seed == renderedSeed ? $"{seed}, current seed" : $"Scout {seed}");
            item.Click += async (_, _) =>
            {
                SeedInput.Text = seed;
                await ScoutSeed(seed);
            };
            menu.Items.Add(item);
        }
        menu.Items.Add(new MenuFlyoutSeparator());
        var clear = new MenuFlyoutItem { Text = "Clear history", Icon = new FontIcon { Glyph = "\uE894" } };
        clear.Click += (_, _) =>
        {
            history.Clear();
            RecentButton.Visibility = Visibility.Collapsed;
            SeedInput.Focus(FocusState.Programmatic);
        };
        menu.Items.Add(clear);
        menu.ShowAt(RecentButton);
    }

    private void UpdateDailyHeading() =>
        DailyHeading.Text = $"{DateTime.UtcNow:dddd, MMMM d} · UTC";

    private async void CopySeed_Click(object sender, RoutedEventArgs e)
    {
        if (!SeedCode.IsScoutable(SeedInput.Text)) return;
        var generation = ++seedCopyGeneration;
        Copy(SeedInput.Text);
        CopySeedIcon.Glyph = "\uE73E";
        await Task.Delay(1400);
        if (generation == seedCopyGeneration && !windowClosed) CopySeedIcon.Glyph = "\uE8C8";
    }

    private async void Shortcuts_Click(object sender, RoutedEventArgs e)
    {
        var panel = new StackPanel { Spacing = 10 };
        var community = CommunityWorkspace.Visibility == Visibility.Visible;
        (string, string)[] commands = community
            ? [
                ("Ctrl+L", "Select the private link"),
                ("Enter", "Join from the link field"),
                ("Ctrl+F", "Filter public searches"),
                ("F5", "Refresh public searches"),
            ]
            : new (string, string)[]
        {
            ("Ctrl+1", "Focus query"),
            ("Ctrl+2", "Focus results"),
            ("Ctrl+3", "Focus Scout"),
            ("Ctrl+N", "Add a requirement"),
            ("Ctrl+Enter", "Start or cancel search"),
            ("Ctrl+O", "Open a query or results file"),
            ("Ctrl+F", "Filter results"),
            ("Enter", "Scout the first filtered result"),
            ("Esc", "Clear the filter"),
            ("Ctrl+C", "Copy the selected result"),
            ("Ctrl+L", "Select the seed or daily date"),
            ("Ctrl+G", "Find a floor or item in Scout"),
            ("J / K", "Scout the next or previous result"),
            ("I", "Inspect the next item on a focused map"),
            ("+ / − / 0", "Zoom in, zoom out or fit the map"),
        };
        foreach (var (keys, command) in commands)
        {
            var row = new Grid { ColumnSpacing = 16 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(108) });
            row.ColumnDefinitions.Add(new ColumnDefinition());
            row.Children.Add(new Border
            {
                CornerRadius = new CornerRadius(4), Padding = new Thickness(8, 4, 8, 4),
                HorizontalAlignment = HorizontalAlignment.Left,
                Background = ThemeBrush("SubtleFillColorSecondaryBrush", Microsoft.UI.Colors.Transparent),
                Child = new TextBlock { Text = keys, FontFamily = (Microsoft.UI.Xaml.Media.FontFamily)Application.Current.Resources["MonoFont"] },
            });
            var label = new TextBlock { Text = command, TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center };
            Grid.SetColumn(label, 1);
            row.Children.Add(label);
            panel.Children.Add(row);
        }
        await TryShowDialogAsync(new ContentDialog
        {
            XamlRoot = Root.XamlRoot, Title = community ? "Community shortcuts" : "Finder shortcuts", CloseButtonText = "Done",
            Content = VerticalScrollView(panel, 440, 380),
        });
    }
}
