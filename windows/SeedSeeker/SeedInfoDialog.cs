// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Text;

namespace SeedSeeker;

internal static class SeedInfoDialog
{
    public static async Task ShowAsync(XamlRoot root, string seed, ScoutItemMappings mappings)
    {
        var content = new StackPanel { Spacing = 10, Width = 321 };
        var search = new TextBox { PlaceholderText = "Find by item or appearance" };
        AutomationProperties.SetName(search, search.PlaceholderText);
        var detail = new TextBlock { TextWrapping = TextWrapping.Wrap, MinHeight = 38, FontWeight = FontWeights.SemiBold };
        AutomationProperties.SetLiveSetting(detail, AutomationLiveSetting.Polite);
        content.Children.Add(new TextBlock { Text = seed, FontFamily = new FontFamily("Cascadia Mono, Consolas"), FontSize = 18 });
        content.Children.Add(search);
        content.Children.Add(detail);
        var artwork = ItemMappingArtwork.Shared;
        var tiles = new List<(Button Button, string Label)>();
        Button? selected = null;
        void Update()
        {
            var query = search.Text.Trim();
            var matches = new List<string>();
            foreach (var (tile, label) in tiles)
            {
                var match = label.Contains(query, StringComparison.OrdinalIgnoreCase);
                tile.Opacity = match ? 1 : .25;
                tile.IsHitTestVisible = tile.IsTabStop = match;
                tile.Background = tile == selected ? Palette.AmberFill : new SolidColorBrush(Microsoft.UI.Colors.Transparent);
                if (match) matches.Add(label);
            }
            detail.Text = selected is not null ? AutomationProperties.GetName(selected)
                : query.Length == 0 ? "Select an icon to identify it."
                : matches.Count switch
                {
                    0 => "No matching items",
                    1 => matches[0],
                    _ => $"{matches.Count} matches · Select an icon for details",
                };
        }
        search.TextChanged += (_, _) => { selected = null; Update(); };
        foreach (var (category, title, entries) in new[] {
            ("potions", "Potions", mappings.Potions), ("scrolls", "Scrolls", mappings.Scrolls), ("rings", "Rings", mappings.Rings),
        })
        {
            var group = new StackPanel { Spacing = 6 };
            group.Children.Add(new TextBlock { Text = title, FontWeight = FontWeights.SemiBold });
            var grid = new Grid { ColumnSpacing = artwork.SlotGap * 3, RowSpacing = artwork.SlotGap * 3 };
            for (var i = 0; i < 6; i++) grid.ColumnDefinitions.Add(new ColumnDefinition());
            for (var i = 0; i < 2; i++) grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            for (var index = 0; index < entries.Count; index++)
            {
                var entry = entries[index];
                // A subtle button: no fill at rest, the Fluent subtle fills under
                // the pointer, and the palette's yellow while its name is shown.
                var button = new Button {
                    Content = new MappingSprite(entry, artwork.Categories[category], index),
                    Padding = new Thickness(0), BorderThickness = new Thickness(0),
                    MinWidth = 0, MinHeight = 0, CornerRadius = new CornerRadius(4),
                    Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
                };
                button.Resources["ButtonBackgroundPointerOver"] = Application.Current.Resources["SubtleFillColorSecondaryBrush"];
                button.Resources["ButtonBackgroundPressed"] = Application.Current.Resources["SubtleFillColorTertiaryBrush"];
                AutomationProperties.SetName(button, entry.Label);
                ToolTipService.SetToolTip(button, entry.Label);
                tiles.Add((button, entry.Label));
                button.Click += (_, _) => { selected = selected == button ? null : button; Update(); };
                Grid.SetColumn(button, index % 6); Grid.SetRow(button, index / 6);
                grid.Children.Add(button);
            }
            group.Children.Add(grid); content.Children.Add(group);
        }
        Update();
        var dialog = new ContentDialog {
            XamlRoot = root, Title = "Seed information", CloseButtonText = "Close",
            Content = new ScrollViewer { Content = content, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled },
        };
        await dialog.ShowAsync();
    }

    private sealed class MappingSprite : Grid
    {
        private readonly Image image = new() { Stretch = Stretch.Fill };
        private readonly ScoutItemMapping entry;
        private readonly MappingArt art;
        private readonly int classIndex;
        private XamlRoot? attachedRoot;
        private int generation;

        public MappingSprite(ScoutItemMapping entry, MappingArt art, int classIndex)
        {
            this.entry = entry; this.art = art; this.classIndex = classIndex;
            Width = Height = ItemMappingArtwork.Shared.SlotSize * 3;
            Children.Add(image);
            IsHitTestVisible = false;
            Loaded += (_, _) => {
                attachedRoot = XamlRoot;
                if (attachedRoot is not null) attachedRoot.Changed += ScaleChanged;
                Render();
            };
            Unloaded += (_, _) => {
                generation++;
                if (attachedRoot is not null) attachedRoot.Changed -= ScaleChanged;
                attachedRoot = null;
            };
        }

        private void ScaleChanged(XamlRoot sender, XamlRootChangedEventArgs args) => Render();
        private async void Render()
        {
            var token = ++generation;
            var atlas = await ItemAtlas.GetAsync();
            if (token != generation || atlas is null) return;
            var size = (int)Math.Max(1, Math.Round(Width * (XamlRoot?.RasterizationScale ?? 1)));
            image.Source = atlas.MappingSprite(entry, art, classIndex, size);
        }
    }
}
