import SeedSeekerKit
import SwiftUI

/// A qualifier beside a chip's name — an item chip's or the resin chip's —
/// tinted by the core's style: the upgrade green, the resin the resin chip
/// counts mint (its amount and "Mage +2"), a filter yellow. A tag with hover
/// text of its own shows it over the chip's.
struct RequirementTagView: View {
    let tag: ChipTag

    var body: some View {
        if let tooltip = tag.tooltip {
            label.help(tooltip)
        } else {
            label
        }
    }

    private var label: some View {
        Text(tag.text)
            .font(.system(size: 11, weight: .semibold, design: .monospaced))
            .lineLimit(1)
            .fixedSize(horizontal: true, vertical: false)
            .foregroundStyle(colour)
            .padding(.horizontal, 4)
            .background(colour.opacity(0.13), in: RoundedRectangle(cornerRadius: 4))
    }

    private var colour: Color {
        switch tag.style {
        case .upgrade: return .shatteredGreen
        case .credit: return .shatteredMint
        case .plain: return .shatteredYellow
        }
    }
}

/// A chip's stack badges: how many of it (×N, or ≤N once the levels are being
/// counted) and the combined level (Σ ≥ T). Clicking one adjusts it in place.
struct StackBadgesView: View {
    /// The chip — on its own or a cluster member — as this pass of the board
    /// drew it; its key survives every edit the steppers make.
    let chip: BoardChip
    /// The badges to draw: the chip's own, or those it keeps while one of
    /// its items is in flight.
    let badges: BoardBadges
    let perform: ([BoardEdit]) -> BoardRefusal?
    @State private var editingCount = false
    @State private var editingTotal = false

    var body: some View {
        HStack(spacing: 3) {
            if let badge = badges.count {
                Button { editingCount = true } label: { badgeView(badge.text) }
                    .buttonStyle(.plain)
                    .help(badge.tooltip)
                    .popover(isPresented: $editingCount, arrowEdge: .bottom) {
                        // A hand-written stack on a chip that cannot grow
                        // may only be shrunk.
                        Stepper(value: countBinding, in: chip.stack.countRange) {
                            LabeledContent("How many") {
                                Text(chip.stack.countText).monospacedDigit().foregroundStyle(.secondary)
                            }
                        }
                        .padding(14).frame(width: 200)
                    }
            }
            if let badge = badges.total {
                Button { editingTotal = true } label: { badgeView(badge.text) }
                    .buttonStyle(.plain)
                    .help(badge.tooltip)
                    .popover(isPresented: $editingTotal, arrowEdge: .bottom) {
                        Stepper(value: totalBinding, in: chip.stack.totalRange) {
                            LabeledContent("Combined level") {
                                Text(chip.stack.totalText).monospacedDigit().foregroundStyle(.secondary)
                            }
                        }
                        .padding(14).frame(width: 210)
                    }
            }
        }
    }

    /// Both badges wear the chip's own tag style: they read as one more thing
    /// the chip says about itself, and what they say already tells them apart,
    /// where a filled pill among flat tags claimed an emphasis a count does
    /// not want.
    private func badgeView(_ text: String) -> some View {
        Text(text)
            .font(.system(size: 11, weight: .semibold, design: .monospaced))
            .foregroundStyle(Color.shatteredYellow)
            .padding(.horizontal, 4)
            .background(Color.shatteredYellow.opacity(0.13), in: RoundedRectangle(cornerRadius: 4))
    }

    private var countBinding: Binding<Int> {
        Binding(get: { chip.stack.count }, set: { value in
            _ = perform([.setCount(chip.key, value)])
        })
    }

    private var totalBinding: Binding<Int> {
        Binding(get: { chip.stack.total ?? 1 }, set: { value in
            _ = perform([.setTotal(chip.key, value)])
        })
    }
}
