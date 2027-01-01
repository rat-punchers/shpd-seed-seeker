import SeedSeekerKit
import SwiftUI

/// The glows a board chip's sprite pulses through: the full selected set in
/// catalog order, as the web's effectGlows does. "Any enchantment" has no
/// fixed sprite colour of its own.
func chipGlows(_ effect: ChipEffect?) -> [ItemGlow] {
    (effect?.glowNames ?? []).map { enchantmentGlows[$0] ?? curseGlow }
}

/// Keep the enchantment count readable without a multicolor badge.
struct RequirementEffectBadge: View {
    let effect: ChipEffect?
    let isWildcard: Bool

    @ViewBuilder var body: some View {
        let names = effect?.glowNames ?? []
        if names.count > 1 {
            Text("\(names.count) effects").font(.caption2).foregroundStyle(.secondary)
        } else if effect?.anyEnchantment == true {
            Text("Any effect").font(.caption2).foregroundStyle(.secondary)
        } else if isWildcard, let first = names.first {
            Text(first.capitalized).font(.caption2).foregroundStyle(AppTheme.accent)
        }
    }
}
