// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Compact clickable item tile matching web-v2's `ItemSlot` semantics:
/// seeded sprite + glow, enchantment/curse border, upgrade tier badge,
/// stack quantity badge, dashed variable border, and matched highlight ring.
struct AnalyzeItemSlot: View {
    let item: SeedReportDocument.Item
    let ringGems: RingGems?
    let onInspect: () -> Void

    private var borderColor: Color {
        AnalyzeReportHelpers.effectBorderColor(item) ?? Color.white.opacity(0.1)
    }

    private var borderWidth: CGFloat {
        AnalyzeReportHelpers.effectBorderColor(item) != nil ? 2 : 1
    }

    private var isVariable: Bool { item.prediction == "variable" }

    private var upgradeText: String? {
        let level = item.displayedUpgrade
        if level > 0 { return "+\(level)" }
        if level < 0 { return "\(level)" }
        return nil
    }

    private var quantityText: String? {
        guard let qty = item.ranges?.quantity else { return nil }
        if qty.min != qty.max { return "\(qty.min)–\(qty.max)" }
        return qty.min > 1 ? "\(qty.min)" : nil
    }

    var body: some View {
        Button(action: onInspect) {
            VStack(spacing: 4) {
                ZStack {
                    RoundedRectangle(cornerRadius: 9)
                        .fill(AppTheme.raised)
                    AnalyzeItemSpriteView(item: item, ringGems: ringGems, pointSize: 28)
                        .opacity(item.excluded ? 0.35 : 1)
                }
                .frame(width: 48, height: 48)
                .overlay(alignment: .topLeading) {
                    if let quantityText {
                        Text(quantityText)
                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                            .foregroundStyle(AppTheme.seed)
                            .padding(.horizontal, 3)
                            .background(Color.black.opacity(0.7), in: RoundedRectangle(cornerRadius: 4))
                            .padding(2)
                    }
                }
                .overlay(alignment: .bottomTrailing) {
                    if let upgradeText {
                        Text(upgradeText)
                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                            .foregroundStyle(AnalyzeReportHelpers.upgradeTierColor(item.displayedUpgrade))
                            .padding(.horizontal, 3)
                            .background(Color.black.opacity(0.75), in: RoundedRectangle(cornerRadius: 4))
                            .padding(2)
                    }
                }
                .overlay {
                    RoundedRectangle(cornerRadius: 9)
                        .strokeBorder(
                            borderColor,
                            style: StrokeStyle(
                                lineWidth: borderWidth,
                                dash: isVariable ? [4, 3] : []
                            )
                        )
                }
                .overlay {
                    if item.matched {
                        RoundedRectangle(cornerRadius: 11)
                            .strokeBorder(AppTheme.accent, lineWidth: 2)
                            .padding(-2)
                    }
                }

                Text(item.name)
                    .font(.caption2)
                    .foregroundStyle(item.excluded ? .secondary : .primary)
                    .lineLimit(2)
                    .multilineTextAlignment(.center)
            }
            .frame(maxWidth: .infinity, minHeight: 74, alignment: .top)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(accessibilityTitle)
    }

    private var accessibilityTitle: String {
        let parts = AnalyzeReportHelpers.itemTitleParts(item)
        var text = "\(parts.prefix ?? "")\(parts.name)\(parts.suffix ?? "")"
        if let upgrade = parts.upgrade { text += " \(upgrade)" }
        if item.cursed { text += ", cursed" }
        if item.matched { text += ", matches query" }
        return text
    }
}

/// Reusable item grid used by floor item sections and quest cards.
struct AnalyzeItemGrid: View {
    let items: [SeedReportDocument.Item]
    let ringGems: RingGems?
    let onInspect: (SeedReportDocument.Item) -> Void

    var body: some View {
        LazyVGrid(
            columns: [GridItem(.adaptive(minimum: 68), spacing: 8)],
            alignment: .leading,
            spacing: 8
        ) {
            ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                AnalyzeItemSlot(item: item, ringGems: ringGems) {
                    onInspect(item)
                }
            }
        }
    }
}

/// Splits non-quest floor items into Notable (always shown), Other items, and Shop.
struct AnalyzeFloorItemSections: View {
    let groups: AnalyzeReportHelpers.FloorGroups
    let ringGems: RingGems?
    let onInspect: (SeedReportDocument.Item) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            itemGroup("Notable", groups.notable, emptyMessage: "No notable items on this floor.")
            if !groups.other.isEmpty {
                itemGroup("Other items", groups.other, emptyMessage: nil)
            }
            if !groups.shop.isEmpty {
                itemGroup("Shop", groups.shop, emptyMessage: nil)
            }
        }
    }

    private func itemGroup(
        _ title: String,
        _ items: [SeedReportDocument.Item],
        emptyMessage: String?
    ) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            AnalyzeGroupHeading(
                title: title,
                count: items.count,
                hasVariable: items.contains { $0.prediction == "variable" }
            )
            if items.isEmpty, let emptyMessage {
                Text(emptyMessage)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            } else {
                AnalyzeItemGrid(items: items, ringGems: ringGems, onInspect: onInspect)
            }
        }
    }
}

private struct AnalyzeGroupHeading: View {
    let title: String
    let count: Int
    let hasVariable: Bool
    @State private var showingVariableInfo = false

    var body: some View {
        HStack(spacing: 6) {
            Text(title)
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)
            if count > 0 {
                Text("\(count)")
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.tertiary)
            }
            if hasVariable {
                Button {
                    showingVariableInfo = true
                } label: {
                    Image(systemName: "info.circle")
                        .font(.caption)
                        .foregroundStyle(.orange)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Varies with gameplay")
                .popover(isPresented: $showingVariableInfo) {
                    Text("Dashed items can shift based on earlier gameplay choices, such as dungeon drops or deck draws.")
                        .font(.caption)
                        .padding(12)
                        .frame(maxWidth: 260)
                        .presentationCompactAdaptation(.popover)
                }
            }
        }
    }
}
