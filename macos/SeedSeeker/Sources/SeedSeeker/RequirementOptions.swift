import SeedSeekerKit
import SwiftUI

extension RequirementEditor {
    @ViewBuilder var transmutationControls: some View {
        Toggle(form.transmutations.label,
               isOn: flag(form.transmutations.enabled) { .transmutationsEnabled($0) })
        if form.transmutations.enabled {
            // The value in words is the whole reading (`At most 3`).
            Stepper(value: number(form.transmutations.value) { .transmutations($0) },
                    in: form.transmutations.range) {
                Text(form.transmutations.valueLabel).monospacedDigit().foregroundStyle(.secondary)
            }
        }
        if form.transmutations.captionVisible { caption(form.transmutations.caption) }
    }

    /// A help text of the form's, under what it explains.
    @ViewBuilder func caption(_ text: String?) -> some View {
        if let text {
            Text(text).font(.caption).foregroundStyle(.secondary)
        }
    }

    /// A mode's value in words, and a slider over the bounds the core gives.
    func valueSlider(_ control: SheetModeRange,
                             _ change: @escaping @Sendable (Int) -> SheetChange) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            LabeledContent(control.modeLabel) {
                Text(control.valueLabel).fontWeight(.semibold).monospacedDigit().foregroundStyle(Color.shatteredYellow)
            }
            if control.isAdjustable {
                Slider(value: slider(control.value, change),
                       in: Double(control.min)...Double(control.max), step: 1)
            }
        }
    }

    /// How much resin, and whether the Mage's wand counts. The donors'
    /// filter is the placement section's while the resin is picked.
    var resinSection: some View {
        Section("Arcane Resin") {
            // The section's label names both the Amount/Auto choice and the
            // amount itself.
            Picker(form.resin.label, selection: flag(form.resin.auto) { .resinAuto($0) }) {
                ForEach(form.resin.modes) { option in
                    Text(option.label).tag(option.value)
                }
            }.pickerStyle(.segmented)
            if form.resin.auto {
                if let explanation = form.resin.caption {
                    Text(explanation).foregroundStyle(.secondary)
                }
            } else {
                Stepper(value: number(form.resin.wholeAmount ?? form.resin.min) { .resinAmount(Double($0)) },
                        in: form.resin.range) {
                    LabeledContent(form.resin.label) {
                        Text(form.resin.amountText).monospacedDigit().foregroundStyle(.secondary)
                    }
                }
            }
            if form.resin.includeMageWand.visible {
                Toggle(form.resin.includeMageWand.label,
                       isOn: flag(form.resin.includeMageWand.value) { .includeMageWand($0) })
                    .toggleStyle(.checkbox)
                caption(form.resin.includeMageWand.caption)
            }
        }
    }

    /// The core hides the per-item upgrade while a combined level speaks for
    /// the whole stack.
    var upgradeSection: some View {
        Section("Upgrade level") {
            Picker("Predicate", selection: pick(form.upgrade.mode) { .upgradeMode($0) }) {
                ForEach(form.upgrade.modes) { option in
                    Text(option.label).tag(option.value ?? "")
                }
            }
            .pickerStyle(.segmented)
            if form.upgrade.valueVisible { valueSlider(form.upgrade) { .upgrade($0) } }
        }
    }

    var stackSection: some View {
        Section(form.stack.label) {
            // The section's label is the count's; the stepper reads `×2`,
            // and VoiceOver hears it under the section's label.
            Stepper(value: number(form.stack.count) { .count($0) }, in: form.stack.range) {
                Text(form.stack.valueLabel).monospacedDigit().foregroundStyle(.secondary)
            }
            .accessibilityLabel(Text(form.stack.label))
            .accessibilityValue(Text(form.stack.valueLabel))
            // The chip's own floor limit describes one copy; the extras are
            // placed by a bound of their own.
            if form.stack.copyDepth.visible {
                floorControl(form.stack.copyDepth, enable: { .copyDepthEnabled($0) },
                             move: { .copyDepth($0) })
            }
            if form.stack.countLevels.visible {
                Toggle(form.stack.countLevels.label,
                       isOn: flag(form.stack.countLevels.enabled) { .countLevels($0) })
                // The help explains the switch, so it shows beside it on or off.
                if form.stack.countLevels.captionVisible { caption(form.stack.countLevels.caption) }
                if form.stack.countLevels.enabled {
                    // The value in words is the whole reading (`≥ 5 across up to 2`).
                    Text(form.stack.countLevels.valueLabel).fontWeight(.semibold).monospacedDigit().foregroundStyle(Color.shatteredYellow)
                    if form.stack.countLevels.isAdjustable {
                        Slider(value: slider(form.stack.countLevels.value) { .total($0) },
                               in: Double(form.stack.countLevels.min)...Double(form.stack.countLevels.max),
                               step: 1)
                            .accessibilityValue(Text(form.stack.countLevels.valueLabel))
                    }
                }
            }
        }
    }

    var effectSection: some View {
        Section(form.effect.label) {
            WideSegmentedPicker(
                options: form.effect.modes.map { ($0.label, $0.value ?? "") },
                selection: pick(form.effect.mode) { .effectMode($0) },
                accessibilityLabel: form.effect.label)
                .frame(maxWidth: .infinity)
            if form.effect.choicesVisible {
                ForEach(form.effect.groups) { group in
                    effectGrid(group.label, choices: form.effect.choices(in: group.value))
                }
                Text(form.effect.caption).font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    func effectGrid(_ title: String, choices: [SheetEffectChoice]) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(title).font(.callout.weight(.medium))
                Spacer()
                Text("\(choices.filter(\.selected).count) selected").font(.caption).foregroundStyle(.secondary)
            }
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), alignment: .leading), count: 3),
                      alignment: .leading, spacing: 4) {
                ForEach(choices) { effect in
                    Toggle(effect.label, isOn: flag(effect.selected) { _ in .toggleEffect(effect.value) })
                        .toggleStyle(.checkbox)
                }
            }
        }
    }

    /// Where the item lies — or, while the resin is picked, the donor wands.
    var placementSection: some View {
        Section(form.resin.visible ? "Donor wands" : "Source and placement") {
            if form.allowExtraCopies.visible {
                Toggle(form.allowExtraCopies.label, isOn: flag(form.allowExtraCopies.value) { .allowExtraCopies($0) })
                    .toggleStyle(.checkbox)
                caption(form.allowExtraCopies.caption)
            }
            if form.excludeResin.visible {
                Toggle(form.excludeResin.label, isOn: flag(form.excludeResin.value) { .excludeResin($0) })
                    .toggleStyle(.checkbox)
                caption(form.excludeResin.caption)
            }
            if form.uncursed.visible {
                Toggle(form.uncursed.label, isOn: flag(form.uncursed.value) { .uncursed($0) })
                    .toggleStyle(.checkbox)
                caption(form.uncursed.caption)
            }
            if form.source.visible {
                Picker("Source", selection: pickOptional(form.source.value) { .source($0) }) {
                    ForEach(form.source.options) { option in
                        Text(option.label).tag(option.value)
                    }
                }
            }
            if form.floorLimit.visible {
                floorControl(form.floorLimit, enable: { .floorLimitEnabled($0) },
                             move: { .floorLimit($0) })
            }
        }
    }

    /// A floor limit: the core's switch and, while it is on, a slider over
    /// the floors it offers.
    @ViewBuilder
    func floorControl(_ control: SheetFloorToggle,
                              enable: @escaping @Sendable (Bool) -> SheetChange,
                              move: @escaping @Sendable (Int) -> SheetChange) -> some View {
        Toggle(control.label, isOn: flag(control.enabled, enable))
        if control.enabled {
            Text(control.valueLabel).fontWeight(.semibold).monospacedDigit().foregroundStyle(Color.shatteredYellow)
            Slider(value: Binding(get: { Double(control.index) }, set: { position in
                guard let floor = control.floor(at: Int(position.rounded())),
                      floor != control.value else { return }
                send(move(floor))
            }), in: 0...Double(max(1, control.options.count - 1)), step: 1)
                .accessibilityValue(Text(control.valueLabel))
        }
    }

    // MARK: Changes

    /// Sends one change; the core's answer is the sheet shown next. A change
    /// the core cannot apply leaves the sheet as it was.
    func send(_ change: SheetChange) {
        if let next = sheet.changing(change) { sheet = next }
    }

    // Each control reads the form and sends a change when it moves — none
    // when it lands on the value shown, since sliders repeat theirs.

    func flag(_ value: Bool, _ change: @escaping @Sendable (Bool) -> SheetChange) -> Binding<Bool> {
        Binding(get: { value }, set: { next in
            if next != value { send(change(next)) }
        })
    }

    func number(_ value: Int, _ change: @escaping @Sendable (Int) -> SheetChange) -> Binding<Int> {
        Binding(get: { value }, set: { next in
            if next != value { send(change(next)) }
        })
    }

    func slider(_ value: Int, _ change: @escaping @Sendable (Int) -> SheetChange) -> Binding<Double> {
        Binding(get: { Double(value) }, set: { next in
            let rounded = Int(next.rounded())
            if rounded != value { send(change(rounded)) }
        })
    }

    func pick(_ value: String, _ change: @escaping @Sendable (String) -> SheetChange) -> Binding<String> {
        Binding(get: { value }, set: { next in
            if next != value { send(change(next)) }
        })
    }

    func pickOptional(_ value: String?,
                              _ change: @escaping @Sendable (String?) -> SheetChange) -> Binding<String?> {
        Binding(get: { value }, set: { next in
            if next != value { send(change(next)) }
        })
    }
}
