// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit

extension RequirementsEditor {
    var detailsPage: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                if form.blanket {
                    Label("Match one of your required items or an Arcane Resin donor.", systemImage: "square.3.layers.3d")
                        .font(.subheadline).foregroundStyle(AppTheme.lavender)
                }
                if form.transmutations.visible || form.selectTrinket.visible { trinketControls.fieldPanel() }
                if form.tier.visible { tierControls.fieldPanel() }
                if form.upgrade.visible { upgradeControls.fieldPanel() }
                if form.effect.visible { effectControls.fieldPanel() }
                if form.uncursed.visible || form.source.visible || form.floorLimit.visible { placementControls.fieldPanel() }
                if form.allowExtraCopies.visible {
                    VStack(alignment: .leading, spacing: 8) {
                        Toggle(form.allowExtraCopies.label, isOn: flag(form.allowExtraCopies.value) { .allowExtraCopies($0) })
                        explanation(form.allowExtraCopies.caption)
                    }.fieldPanel()
                }
                if form.excludeResin.visible {
                    VStack(alignment: .leading, spacing: 8) {
                        Toggle(form.excludeResin.label, isOn: flag(form.excludeResin.value) { .excludeResin($0) })
                        explanation(form.excludeResin.caption)
                    }.fieldPanel()
                }
                // A cluster member's stack is its own, so its sheet shows it
                // like a lone chip's.
                if form.stack.visible { stackControls.fieldPanel() }
            }
            .padding(16)
        }
    }

    /// Transmutations, and choosing a trinket at +3.
    private var trinketControls: some View {
        VStack(alignment: .leading, spacing: 12) {
            if form.transmutations.visible {
                Toggle(form.transmutations.label,
                       isOn: flag(form.transmutations.enabled) { .transmutationsEnabled($0) })
                if form.transmutations.enabled {
                    // The value in words is the whole reading (`At most 3`).
                    Stepper(value: number(form.transmutations.value) { .transmutations($0) },
                            in: form.transmutations.range) {
                        Text(form.transmutations.valueLabel).foregroundStyle(.tint)
                    }
                }
                if form.transmutations.captionVisible { explanation(form.transmutations.caption) }
            }
            if form.selectTrinket.visible {
                Toggle(form.selectTrinket.label, isOn: flag(form.selectTrinket.value) { .selectTrinket($0) })
                explanation(form.selectTrinket.caption)
            }
        }
    }

    private var tierControls: some View {
        VStack(alignment: .leading, spacing: 10) {
            heading("Tier")
            RequirementSegmentedControl(title: "Tier", options: form.tier.modes.map { ($0.value ?? "", $0.label) },
                                        selection: pick(form.tier.mode) { .tierMode($0) })
            if form.tier.valueVisible { valueSlider(form.tier) { .tier($0) } }
        }
    }

    private var upgradeControls: some View {
        VStack(alignment: .leading, spacing: 10) {
            heading("Upgrade")
            RequirementSegmentedControl(title: "Upgrade", options: form.upgrade.modes.map { ($0.value ?? "", $0.label) },
                                        selection: pick(form.upgrade.mode) { .upgradeMode($0) })
            if form.upgrade.valueVisible { valueSlider(form.upgrade, isUpgrade: true) { .upgrade($0) } }
        }
    }

    /// A mode's value in words, and a slider over the bounds the core gives.
    private func valueSlider(_ control: SheetModeRange, isUpgrade: Bool = false,
                             _ change: @escaping @Sendable (Int) -> SheetChange) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            valueRow(control.modeLabel, control.valueLabel, isUpgrade: isUpgrade)
            if control.isAdjustable {
                RequirementGraduatedSlider(title: control.modeLabel, value: slider(control.value, change),
                                           bounds: Double(control.min)...Double(control.max))
            }
        }
    }

    private var effectControls: some View {
        VStack(alignment: .leading, spacing: 10) {
            heading(form.effect.label)
            RequirementSegmentedControl(title: form.effect.label,
                                        options: form.effect.modes.map { ($0.value ?? "", $0.label) },
                                        selection: pick(form.effect.mode) { .effectMode($0) })
            if form.effect.choicesVisible {
                ForEach(form.effect.groups) { group in
                    effectGrid(heading: group.label, choices: form.effect.choices(in: group.value))
                }
                explanation(form.effect.caption)
            }
        }
    }

    private func effectGrid(heading: String, choices: [SheetEffectChoice]) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 12) {
                Rectangle().fill(Color(uiColor: .separator)).frame(height: 0.5)
                Text(heading)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .fixedSize()
                Rectangle().fill(Color(uiColor: .separator)).frame(height: 0.5)
            }
            .padding(.vertical, 6)
            GlassEffectContainer(spacing: 8) {
                RequirementsFlowLayout(spacing: 8) {
                    ForEach(choices) { effect in
                        effectChip(effect, color: enchantmentGlows[effect.value].map(AppTheme.glowDisplayColor) ?? AppTheme.curse)
                    }
                }
            }
        }
        .sensoryFeedback(.selection, trigger: choices)
    }

    /// Each enchantment is glass tinted with the colour the item will glow in
    /// the game, so the chosen set reads like the pulsing sprite it describes.
    /// Its marker keeps one size, so choosing never reflows the chips.
    private func effectChip(_ effect: SheetEffectChoice, color: Color) -> some View {
        let selected = effect.selected
        return Button {
            withAnimation(AppTheme.glassSpring(reduceMotion)) { send(.toggleEffect(effect.value)) }
        } label: {
            HStack(spacing: 7) {
                ZStack {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.system(size: 15, weight: .semibold))
                        .symbolRenderingMode(.palette)
                        .foregroundStyle(Color.black.opacity(0.75), color)
                        .scaleEffect(selected ? 1 : 0.4)
                        .opacity(selected ? 1 : 0)
                    Circle().fill(color).frame(width: 8, height: 8)
                        .opacity(selected ? 0 : 0.9)
                }
                .frame(width: 16, height: 16)
                Text(effect.label).font(.subheadline.weight(.medium))
                    .foregroundStyle(selected ? Color.primary : Color.primary.opacity(0.8))
            }
            .padding(.leading, 11).padding(.trailing, 14)
            .frame(minHeight: 40)
            .contentShape(.capsule)
            .glassEffect(.regular.tint(selected ? color.opacity(0.34) : nil).interactive(), in: .capsule)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(effect.label)
        .accessibilityAddTraits(selected ? [.isSelected] : [])
    }

    private var placementControls: some View {
        VStack(alignment: .leading, spacing: 16) {
            if form.uncursed.visible {
                Toggle(form.uncursed.label, isOn: flag(form.uncursed.value) { .uncursed($0) })
                explanation(form.uncursed.caption)
            }
            if form.source.visible {
                RequirementSourceSelector(options: form.source.options,
                                          selection: pickOptional(form.source.value) { .source($0) })
            }
            if form.floorLimit.visible {
                RequirementsFloorControl(control: form.floorLimit,
                                         enabled: flag(form.floorLimit.enabled) { .floorLimitEnabled($0) },
                                         floor: number(form.floorLimit.value) { .floorLimit($0) })
            }
        }
    }

    private var stackControls: some View {
        VStack(alignment: .leading, spacing: 14) {
            Stepper(value: number(form.stack.count) { .count($0) }, in: form.stack.range) {
                HStack { heading(form.stack.label); Spacer(); Text(form.stack.valueLabel).foregroundStyle(.tint) }
            }
            if form.stack.copyDepth.visible {
                RequirementsFloorControl(control: form.stack.copyDepth,
                                         enabled: flag(form.stack.copyDepth.enabled) { .copyDepthEnabled($0) },
                                         floor: number(form.stack.copyDepth.value) { .copyDepth($0) })
            }
            if form.stack.countLevels.visible {
                Toggle(form.stack.countLevels.label, isOn: flag(form.stack.countLevels.enabled) { .countLevels($0) })
                if form.stack.countLevels.captionVisible { explanation(form.stack.countLevels.caption) }
                if form.stack.countLevels.enabled {
                    // The value in words is the whole reading (`≥ 5 across up to 2`).
                    HStack {
                        Spacer()
                        Text(form.stack.countLevels.valueLabel).font(.subheadline).foregroundStyle(.tint)
                    }
                    if form.stack.countLevels.isAdjustable {
                        RequirementGraduatedSlider(title: form.stack.countLevels.label,
                                                   value: slider(form.stack.countLevels.value) { .total($0) },
                                                   bounds: Double(form.stack.countLevels.min)...Double(form.stack.countLevels.max))
                            .accessibilityValue(form.stack.countLevels.valueLabel)
                    }
                }
            }
        }
    }

    private func heading(_ value: String) -> some View { Text(value).font(.headline).foregroundStyle(AppTheme.seed) }
    /// A help text of the form's, under what it explains; nothing for none.
    @ViewBuilder private func explanation(_ value: String?) -> some View {
        if let value {
            Text(value).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
    private func valueRow(_ title: String, _ value: String, isUpgrade: Bool = false) -> some View {
        HStack {
            Text(title)
            Spacer()
            Text(value)
                .foregroundStyle(isUpgrade ? AppTheme.upgrade : AppTheme.accent)
                .fontWeight(isUpgrade ? .bold : .regular)
        }
        .font(.subheadline)
    }

    // Each control reads the form and sends a change when it moves — none
    // when it lands on the value shown, since sliders repeat theirs.

    private func flag(_ value: Bool, _ change: @escaping @Sendable (Bool) -> SheetChange) -> Binding<Bool> {
        Binding(get: { value }, set: { next in
            if next != value { send(change(next)) }
        })
    }

    private func number(_ value: Int, _ change: @escaping @Sendable (Int) -> SheetChange) -> Binding<Int> {
        Binding(get: { value }, set: { next in
            if next != value { send(change(next)) }
        })
    }

    private func slider(_ value: Int, _ change: @escaping @Sendable (Int) -> SheetChange) -> Binding<Double> {
        Binding(get: { Double(value) }, set: { next in
            let rounded = Int(next.rounded())
            if rounded != value { send(change(rounded)) }
        })
    }

    private func pick(_ value: String, _ change: @escaping @Sendable (String) -> SheetChange) -> Binding<String> {
        Binding(get: { value }, set: { next in
            if next != value { send(change(next)) }
        })
    }

    private func pickOptional(_ value: String?,
                              _ change: @escaping @Sendable (String?) -> SheetChange) -> Binding<String?> {
        Binding(get: { value }, set: { next in
            if next != value { send(change(next)) }
        })
    }
}
