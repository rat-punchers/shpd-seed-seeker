// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private async Task<bool> ConfirmChange(string title, string message, string action)
    {
        var dialog = new ContentDialog
        {
            XamlRoot = Content.XamlRoot, Title = title, Content = message, PrimaryButtonText = action,
            CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Close,
        };
        return await TryShowDialogAsync(dialog) == ContentDialogResult.Primary;
    }

    private async void SavePreset_Click(object sender, RoutedEventArgs e)
    {
        var name = new TextBox { Header = "Preset name", PlaceholderText = "My preset" };
        var warning = new TextBlock { TextWrapping = TextWrapping.Wrap, Foreground = Palette.Danger };
        var summary = new TextBlock { Text = ScopeSummary(query), Style = (Style)Application.Current.Resources["Caption"] };
        var panel = new StackPanel { Spacing = 10, Width = 360, Children = { summary, name, warning } };
        var dialog = new ContentDialog
        {
            XamlRoot = Content.XamlRoot, Title = "Save preset", PrimaryButtonText = "Save", CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Primary, Content = panel, IsPrimaryButtonEnabled = false,
        };
        int Existing() => userPresets.FindIndex(x => string.Equals(x.Name, name.Text.Trim(), StringComparison.OrdinalIgnoreCase));
        name.TextChanged += (_, _) =>
        {
            var replacing = Existing() >= 0;
            dialog.IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(name.Text);
            warning.Visibility = Shown(replacing);
            warning.Text = replacing ? "Saving replaces your existing preset with this name." : "";
            dialog.PrimaryButtonText = replacing ? "Replace" : "Save";
            dialog.DefaultButton = replacing ? ContentDialogButton.Close : ContentDialogButton.Primary;
        };
        dialog.Opened += (_, _) => name.Focus(FocusState.Programmatic);
        if (await TryShowDialogAsync(dialog) != ContentDialogResult.Primary || string.IsNullOrWhiteSpace(name.Text)) return;
        var existing = Existing();
        var preset = new QueryPreset { Name = name.Text.Trim(), Query = query.Clone() };
        if (existing >= 0) { preset.Id = userPresets[existing].Id; userPresets[existing] = preset; } else userPresets.Add(preset);
        SavePresets();
        RefreshPresets();
        SetStatusBar($"Saved {preset.Name}.");
    }

    private async void DeletePreset_Click(object sender, RoutedEventArgs e)
    {
        if (PresetPicker.SelectedItem is not QueryPreset { IsBuiltIn: false } preset) return;
        if (!await ConfirmChange("Delete preset?", $"Remove “{preset.Name}” from your saved presets? Your current query stays on the board.", "Delete")) return;
        userPresets.RemoveAll(x => x.Id == preset.Id);
        SavePresets();
        RefreshPresets();
        PresetPicker.Focus(FocusState.Programmatic);
    }

    private async void Challenges_Click(object sender, RoutedEventArgs e)
    {
        var panel = new StackPanel { Width = 400, Spacing = 10 };
        var toggles = new List<(int Mask, ToggleSwitch Toggle)>();
        var count = new TextBlock { Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"], VerticalAlignment = VerticalAlignment.Center };
        var reset = new Button { Content = "Clear all" };
        AutomationProperties.SetLiveSetting(count, Microsoft.UI.Xaml.Automation.Peers.AutomationLiveSetting.Polite);
        void Update()
        {
            var n = toggles.Count(entry => entry.Toggle.IsOn);
            count.Text = n == 0 ? "No challenges enabled" : $"{n} of {toggles.Count} enabled";
            reset.IsEnabled = n > 0;
        }
        reset.Click += (_, _) => { foreach (var entry in toggles) entry.Toggle.IsOn = false; };
        var header = new Grid();
        header.Children.Add(count);
        reset.HorizontalAlignment = HorizontalAlignment.Right;
        header.Children.Add(reset);
        foreach (var group in Challenges.All.GroupBy(entry => entry.ChangesLevelGeneration).OrderByDescending(group => group.Key))
        {
            panel.Children.Add(new TextBlock
            {
                Text = group.Key ? "Changes level generation" : "Doesn’t change seed contents",
                Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"],
            });
            var card = new StackPanel { Spacing = 6 };
            foreach (var entry in group)
            {
                var row = new Grid { ColumnSpacing = 12 };
                row.ColumnDefinitions.Add(new ColumnDefinition());
                row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                row.Children.Add(new TextBlock { Text = entry.Label, VerticalAlignment = VerticalAlignment.Center, TextWrapping = TextWrapping.Wrap });
                var toggle = new ToggleSwitch { IsOn = (query.Challenges & entry.Mask) != 0, Style = (Style)Application.Current.Resources["CompactToggle"] };
                AutomationProperties.SetName(toggle, entry.Label);
                Grid.SetColumn(toggle, 1);
                row.Children.Add(toggle);
                card.Children.Add(row);
                toggles.Add((entry.Mask, toggle));
                toggle.Toggled += (_, _) => Update();
            }
            panel.Children.Add(new Border { Style = (Style)Application.Current.Resources["SettingsCard"], Child = card });
        }
        Update();
        var dialog = new ContentDialog
        {
            XamlRoot = Content.XamlRoot, Title = "Challenges", PrimaryButtonText = "Apply", CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Primary,
            Content = new StackPanel { Spacing = 12, Children = { header, VerticalScrollView(panel, Math.Clamp(Content.XamlRoot.Size.Height - 275, 220, 445)) } },
        };
        if (await TryShowDialogAsync(dialog) != ContentDialogResult.Primary) return;
        query.Challenges = toggles.Where(x => x.Toggle.IsOn).Aggregate(0, (mask, x) => mask | x.Mask);
        RefreshQuery();
        SaveSettings();
    }
}
