// SPDX-License-Identifier: GPL-3.0-or-later
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace SeedSeeker;

public sealed partial class MainWindow
{
    private async Task EditRequirement(Func<RequirementSheet> open)
    {
        RequirementSheet sheet;
        try { sheet = open(); }
        catch (RequirementEditorException error) { await ShowTransferMessage(error.Message); return; }
        var binding = false;
        SheetForm? drawn = null;
        var kind = Picker(); var item = Picker();
        var tierMode = Picker(); var tier = ValueSlider();
        var upgradeMode = Picker(); var upgrade = ValueSlider();
        var effectMode = Picker();
        var effectBoxes = new List<CheckBox>();
        var enchantmentHeading = new TextBlock { Style = (Style)Application.Current.Resources["Caption"] };
        var enchantmentPanel = new WrapPanel { Spacing = 4 };
        var curseHeading = new TextBlock { Style = (Style)Application.Current.Resources["Caption"] };
        var cursePanel = new WrapPanel { Spacing = 4 };
        var curseSection = new StackPanel { Spacing = 4 }; curseSection.Children.Add(curseHeading); curseSection.Children.Add(cursePanel);
        var effectCaption = new TextBlock { TextWrapping = TextWrapping.Wrap, Style = (Style)Application.Current.Resources["Caption"] };
        var effectGrid = new StackPanel { Spacing = 4 }; effectGrid.Children.Add(enchantmentHeading); effectGrid.Children.Add(enchantmentPanel); effectGrid.Children.Add(curseSection); effectGrid.Children.Add(effectCaption);
        var resinLabel = new TextBlock(); var resinMode = Picker();
        var resinAmountLabel = new TextBlock(); var resinAmount = new NumberBox { SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Compact };
        var resinExplanation = Help();
        var mageWand = new CheckBox(); var mageHelp = Help();
        var allowTransmutations = new CheckBox();
        var transmutations = ValueSlider();
        var transmutationCaption = Help();
        var selectTrinket = new CheckBox(); var selectHelp = Help();
        var allowExtraCopies = new CheckBox(); var copiesHelp = Help();
        var excludeResin = new CheckBox(); var resinHelp = Help();
        var uncursed = new CheckBox(); var uncursedHelp = Help();
        var source = Picker();
        var floorToggle = ToggleRow(out var floorRow, out var floorLabel);
        var floorLabels = new OptionLabelConverter(); var floor = FloorChoice(floorLabels);
        var countLabel = new TextBlock();
        var count = new NumberBox { Value = 1, Minimum = 1, Maximum = 1, SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline };
        var copyDepthToggle = new CheckBox();
        var copyDepthLabels = new OptionLabelConverter(); var copyDepth = FloorChoice(copyDepthLabels);
        var totalToggle = new CheckBox(); var totalCaption = Help();
        var total = ValueSlider();
        var errors = new TextBlock { TextWrapping = TextWrapping.Wrap, Foreground = DangerInk };
        Grid Row(string label, Control control) => FormRow(new TextBlock { Text = label }, control);
        Grid FormRow(TextBlock text, Control control)
        {
            if (control is NumberBox numberBox) numberBox.Header = null;
            text.VerticalAlignment = VerticalAlignment.Center; text.TextWrapping = TextWrapping.Wrap;
            var row = new Grid { ColumnSpacing = 12, Visibility = control.Visibility };
            row.ColumnDefinitions.Add(new ColumnDefinition()); row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            control.MinWidth = 210;
            control.MaxWidth = 255;
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetLabeledBy(control, text);
            Grid.SetColumn(control, 1);
            row.Children.Add(text); row.Children.Add(control);
            control.RegisterPropertyChangedCallback(UIElement.VisibilityProperty, (_, _) => row.Visibility = control.Visibility);
            return row;
        }
        TextBlock SectionTitle(string title) => new() { Text = title, Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"], Margin = new Thickness(1, 0, 0, 8) };
        StackPanel Section(TextBlock? title, params UIElement[] rows)
        {
            var body = new StackPanel { Spacing = 12 }; foreach (var row in rows) body.Children.Add(row);
            var section = new StackPanel();
            if (title is not null) section.Children.Add(title);
            section.Children.Add(new Border { Style = (Style)Application.Current.Resources["SettingsCard"], Child = body });
            void Sync() => section.Visibility = rows.Any(row => row.Visibility == Visibility.Visible) ? Visibility.Visible : Visibility.Collapsed;
            foreach (var row in rows) row.RegisterPropertyChangedCallback(UIElement.VisibilityProperty, (_, _) => Sync());
            Sync();
            return section;
        }
        var effectTitle = SectionTitle("");
        var content = new StackPanel { Spacing = 16, Padding = new Thickness(2, 4, 2, 4) };
        foreach (var section in new UIElement[] {
            Section(SectionTitle("Item"), Row("Category", kind), Row("Item", item), Row("Tier", tierMode), tier),
            Section(null, FormRow(resinLabel, resinMode), FormRow(resinAmountLabel, resinAmount), resinExplanation, mageWand, mageHelp),
            Section(SectionTitle("Upgrade level"), Row("Match", upgradeMode), upgrade),
            Section(effectTitle, Row("Effect", effectMode), effectGrid),
            Section(null, allowTransmutations, transmutations, transmutationCaption, selectTrinket, selectHelp, allowExtraCopies, copiesHelp, excludeResin, resinHelp, uncursed, uncursedHelp, Row("Source", source), floorRow, floor),
            Section(SectionTitle("Stack"), FormRow(countLabel, count), copyDepthToggle, copyDepth, totalToggle, totalCaption, total), errors }) content.Children.Add(section);
        var preview = new Border { Style = (Style)Application.Current.Resources["SettingsCard"], IsHitTestVisible = false };
        var catalog = new AutoSuggestBox { PlaceholderText = "Search items in every category", QueryIcon = new SymbolIcon(Symbol.Find) };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(catalog, "Search items in every category");
        var scroll = VerticalScrollView(content, Math.Clamp(Content.XamlRoot.Size.Height - 345, 220, 450), 440);
        var body = new StackPanel { Spacing = 10, Children = { catalog, preview, scroll } };
        var dialog = new ContentDialog { XamlRoot = Content.XamlRoot, CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Primary, Content = body };
        ConfigureCatalog(catalog, dialog, () => sheet, selected =>
        {
            sheet = selected;
            Bind(sheet.Form);
            scroll.ScrollTo(0, 0);
        });

        static Visibility Shown(bool visible) => visible ? Visibility.Visible : Visibility.Collapsed;
        static TextBlock Help() => new() { TextWrapping = TextWrapping.Wrap, Style = (Style)Application.Current.Resources["Caption"] };
        static void Tick(CheckBox box, TextBlock help, SheetToggle toggle)
        {
            box.Content = toggle.Label; box.IsChecked = toggle.Value; box.Visibility = Shown(toggle.Visible);
            help.Text = toggle.Caption ?? ""; help.Visibility = Shown(toggle.Visible && toggle.Caption is not null);
            help.Margin = new Thickness(28, -10, 0, 0);
        }
        static void Fill<T>(ComboBox combo, SheetChoice<T> choice, SheetChoice<T>? drawn)
        {
            combo.Visibility = Shown(choice.Visible);
            if (!choice.SameOptions(drawn)) { combo.Items.Clear(); foreach (var option in choice.Options) combo.Items.Add(option.Label); }
            combo.SelectedIndex = choice.Selected;
        }
        static void SetRange(Slider slider, int minimum, int maximum, int value, string header)
        {
            if (minimum > slider.Maximum) { slider.Maximum = maximum; slider.Minimum = minimum; }
            else { slider.Minimum = minimum; slider.Maximum = maximum; }
            slider.Value = value; slider.Header = header;
        }
        static void Floor(Slider slider, OptionLabelConverter labels, SheetFloor control)
        {
            labels.Labels = [.. control.Options.Select(option => option.Label)];
            SetRange(slider, 0, control.Options.Count - 1, control.Selected, control.ValueLabel);
            slider.Visibility = Shown(control.ShowsValue);
        }
        void Bind(SheetForm form)
        {
            binding = true;
            try
            {
                dialog.Title = form.ResinPicked ? "Arcane Resin" : $"{(form.IsNew ? "New" : "Edit")} {(form.Blanket ? "Blanket " : "")}Requirement";
                preview.Visibility = Shown(form.Preview is not null);
                preview.Child = form.Preview is { } chip ? ChipContent(chip.Face) : null;
                catalog.Visibility = Shown(form.Kind.Visible && form.Item.Visible);
                var editsResin = form.EditsQueryResin(query);
                dialog.PrimaryButtonText = form.IsNew && !editsResin ? "Add" : "Save";
                dialog.SecondaryButtonText = editsResin ? "Remove" : "";
                dialog.IsPrimaryButtonEnabled = form.CanSave;
                Fill(kind, form.Kind, drawn?.Kind);
                Fill(item, form.Item, drawn?.Item);
                Fill(tierMode, form.Tier.Picker, drawn?.Tier.Picker);
                SetRange(tier, form.Tier.Min, form.Tier.Max, form.Tier.Value, form.Tier.ValueLabel); tier.Visibility = Shown(form.Tier.ValueVisible);
                Fill(upgradeMode, form.Upgrade.Picker, drawn?.Upgrade.Picker);
                SetRange(upgrade, form.Upgrade.Min, form.Upgrade.Max, form.Upgrade.Value, form.Upgrade.ValueLabel); upgrade.Visibility = Shown(form.Upgrade.ValueVisible);
                var effect = form.Effect;
                effectTitle.Text = effect.Label;
                Fill(effectMode, effect.Picker, drawn?.Effect.Picker);
                if (!effect.SameChoices(drawn?.Effect))
                {
                    effectBoxes.Clear(); enchantmentPanel.Children.Clear(); cursePanel.Children.Clear();
                    foreach (var choice in effect.Choices)
                    {
                        var name = choice.Value;
                        var box = new CheckBox { Content = choice.Label, MinWidth = 0, Margin = new Thickness(0, 0, 8, 0) };
                        box.Checked += (_, _) => Send(SheetChange.ToggleEffect(name)); box.Unchecked += (_, _) => Send(SheetChange.ToggleEffect(name));
                        effectBoxes.Add(box); (choice.Curse ? cursePanel : enchantmentPanel).Children.Add(box);
                    }
                }
                for (var index = 0; index < effectBoxes.Count; index++) effectBoxes[index].IsChecked = effect.Choices[index].Selected;
                enchantmentHeading.Text = effect.Heading(curse: false) ?? "";
                curseHeading.Text = effect.Heading(curse: true) ?? "";
                curseSection.Visibility = Shown(effect.Heading(curse: true) is not null);
                effectCaption.Text = effect.Caption;
                effectGrid.Visibility = Shown(effect.ChoicesVisible);
                var resin = form.Resin;
                resinLabel.Text = resin.Label;
                Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(resinAmount, resin.Label);
                Fill(resinMode, resin.Picker, drawn?.Resin.Picker);
                resinAmount.Minimum = resin.Min; resinAmount.Maximum = resin.Max; resinAmount.Value = resin.Amount ?? double.NaN;
                resinAmount.Visibility = Shown(resin.Visible && !resin.Auto);
                resinExplanation.Text = resin.Caption; resinExplanation.Visibility = Shown(resin.Visible && resin.Auto);
                Tick(mageWand, mageHelp, resin.IncludeMageWand);
                var transmuting = form.Transmutations;
                allowTransmutations.Content = transmuting.Label; allowTransmutations.IsChecked = transmuting.Enabled; allowTransmutations.Visibility = Shown(transmuting.Visible);
                SetRange(transmutations, transmuting.Min, transmuting.Max, transmuting.Value, transmuting.ValueLabel); transmutations.Visibility = Shown(transmuting.ShowsValue);
                transmutationCaption.Text = transmuting.Caption ?? ""; transmutationCaption.Visibility = Shown(transmuting.CaptionVisible && transmuting.Caption is not null);
                Tick(selectTrinket, selectHelp, form.SelectTrinket);
                Tick(allowExtraCopies, copiesHelp, form.AllowExtraCopies);
                Tick(excludeResin, resinHelp, form.ExcludeResin);
                Tick(uncursed, uncursedHelp, form.Uncursed);
                Fill(source, form.Source, drawn?.Source);
                floorLabel.Text = form.FloorLimit.Label; floorToggle.IsOn = form.FloorLimit.Enabled; floorRow.Visibility = Shown(form.FloorLimit.Visible);
                Floor(floor, floorLabels, form.FloorLimit);
                var stack = form.Stack;
                countLabel.Text = stack.Label;
                count.Minimum = stack.Min; count.Maximum = stack.Max; count.Value = stack.Count; count.Visibility = Shown(stack.Visible);
                copyDepthToggle.Content = stack.CopyDepth.Label; copyDepthToggle.IsChecked = stack.CopyDepth.Enabled; copyDepthToggle.Visibility = Shown(stack.CopyDepth.Visible);
                Floor(copyDepth, copyDepthLabels, stack.CopyDepth);
                var levels = stack.CountLevels;
                totalToggle.Content = levels.Label; totalToggle.IsChecked = levels.Enabled; totalToggle.Visibility = Shown(levels.Visible);
                totalCaption.Text = levels.Caption ?? ""; totalCaption.Visibility = Shown(levels.CaptionVisible && levels.Caption is not null);
                SetRange(total, levels.Min, levels.Max, levels.Value, levels.ValueLabel); total.Visibility = Shown(levels.ShowsValue);
                errors.Text = string.Join("\n", form.Errors); errors.Visibility = Shown(form.Errors.Count > 0);
                drawn = form;
            }
            finally { binding = false; }
        }
        void Send(SheetChange change)
        {
            if (binding) return;
            try { sheet.Change(change); }
            catch (RequirementEditorException ex)
            {
                Bind(sheet.Form);
                errors.Text = ex.Message;
                errors.Visibility = Visibility.Visible;
                return;
            }
            Bind(sheet.Form);
        }
        void Pick<T>(ComboBox combo, Func<SheetForm, SheetChoice<T>> choice, Func<T, SheetChange> change) =>
            combo.SelectionChanged += (_, _) => { if (!binding && combo.SelectedIndex >= 0) Send(change(choice(sheet.Form).Options[combo.SelectedIndex].Value)); };
        void Check(CheckBox box, Func<bool, SheetChange> change)
        {
            box.Checked += (_, _) => Send(change(true));
            box.Unchecked += (_, _) => Send(change(false));
        }
        void Step(Slider slider, Func<double, SheetChange> change) =>
            slider.ValueChanged += (_, args) => { if (!binding) Send(change(args.NewValue)); };
        Pick(kind, form => form.Kind, SheetChange.SetKind);
        Pick(item, form => form.Item, SheetChange.SetItem);
        Pick(tierMode, form => form.Tier.Picker, SheetChange.SetTierMode);
        Step(tier, value => SheetChange.SetTier((int)Math.Round(value)));
        Pick(upgradeMode, form => form.Upgrade.Picker, SheetChange.SetUpgradeMode);
        Step(upgrade, value => SheetChange.SetUpgrade((int)Math.Round(value)));
        Pick(effectMode, form => form.Effect.Picker, SheetChange.SetEffectMode);
        Pick(resinMode, form => form.Resin.Picker, SheetChange.SetResinAuto);
        resinAmount.ValueChanged += (_, args) => Send(SheetChange.SetResinAmount(args.NewValue));
        Check(mageWand, SheetChange.SetIncludeMageWand);
        Check(allowTransmutations, SheetChange.SetTransmutationsEnabled);
        Step(transmutations, value => SheetChange.SetTransmutations((int)Math.Round(value)));
        Check(selectTrinket, SheetChange.SetSelectTrinket);
        Check(allowExtraCopies, SheetChange.SetAllowExtraCopies);
        Check(excludeResin, SheetChange.SetExcludeResin);
        Check(uncursed, SheetChange.SetUncursed);
        Pick(source, form => form.Source, SheetChange.SetSource);
        floorToggle.Toggled += (_, _) => Send(SheetChange.SetFloorLimitEnabled(floorToggle.IsOn));
        Step(floor, position => SheetChange.SetFloorLimit(sheet.Form.FloorLimit.At(position)));
        count.ValueChanged += (_, args) => { if (binding) return; if (double.IsNaN(args.NewValue)) Bind(sheet.Form); else Send(SheetChange.SetCount((int)args.NewValue)); };
        Check(copyDepthToggle, SheetChange.SetCopyDepthEnabled);
        Step(copyDepth, position => SheetChange.SetCopyDepth(sheet.Form.Stack.CopyDepth.At(position)));
        Check(totalToggle, SheetChange.SetCountLevels);
        Step(total, value => SheetChange.SetTotal((int)Math.Round(value)));
        Bind(sheet.Form);

        SheetSave? saved = null;
        dialog.PrimaryButtonClick += (_, args) =>
        {
            try { saved = sheet.Save(query); }
            catch (RequirementEditorException error) { errors.Text = error.Message; errors.Visibility = Visibility.Visible; args.Cancel = true; return; }
            if (saved is null) { Bind(sheet.Form); args.Cancel = true; }
        };
        var result = await TryShowDialogAsync(dialog);
        if (result == ContentDialogResult.Secondary) { RemoveArcaneResin(); return; }
        if (result != ContentDialogResult.Primary || saved is null) return;
        if (saved.ApplyTo(query)) { RefreshQuery(); SaveSettings(); }
        if (saved.Focus is long focus) dropTargets.FirstOrDefault(target => target.Kind == DropKind.Chip && target.Key == focus)?.Element.Focus(FocusState.Programmatic);
    }
    private static ComboBox Picker() => new() { HorizontalAlignment = HorizontalAlignment.Stretch };
    private static Slider ValueSlider() => new() { StepFrequency = 1, TickFrequency = 1, HorizontalAlignment = HorizontalAlignment.Stretch };
    private static Slider FloorChoice(OptionLabelConverter labels) => new()
    {
        StepFrequency = 1, TickFrequency = 1, HorizontalAlignment = HorizontalAlignment.Stretch, ThumbToolTipValueConverter = labels,
    };
    private static ToggleSwitch ToggleRow(out Grid row, out TextBlock label)
    {
        var toggle = new ToggleSwitch { MinWidth = 0, Width = 44, OnContent = "", OffContent = "", Margin = new Thickness(0, -6, 0, -6), VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Right };
        row = new Grid { ColumnSpacing = 12 }; row.ColumnDefinitions.Add(new ColumnDefinition()); row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        label = new TextBlock { VerticalAlignment = VerticalAlignment.Center }; Grid.SetColumn(toggle, 1); row.Children.Add(label); row.Children.Add(toggle);
        return toggle;
    }

}
