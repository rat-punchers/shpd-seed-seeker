// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Preserve the real item sprite and use system text for quantities and upgrades.
struct AnalyzeItemSlot: View {
    let item: SeedReportDocument.Item
    let ringGems: RingGems?
    let onInspect: () -> Void

    private var borderColor: Color {
        AnalyzeReportHelpers.effectBorderColor(item) ?? AppTheme.separator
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
                        badge(quantityText, color: .primary)
                    }
                }
                .overlay(alignment: .bottomTrailing) {
                    if let upgradeText {
                        badge(upgradeText, color: item.displayedUpgrade > 0 ? AppTheme.accent : AppTheme.curse)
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

    private func badge(_ value: String, color: Color) -> some View {
        Text(value)
            .font(.caption2.monospacedDigit().weight(.bold)).foregroundStyle(color)
            .padding(.horizontal, 3).padding(.vertical, 1)
            .background(AppTheme.surface, in: .rect(cornerRadius: 4))
            .padding(2)
    }

    private var accessibilityTitle: String {
        let parts = AnalyzeReportHelpers.itemTitleParts(item)
        var text = "\(parts.prefix ?? "")\(parts.name)\(parts.suffix ?? "")"
        if let upgrade = parts.upgrade { text += " \(upgrade)" }
        if let quantityText { text += ", quantity \(quantityText)" }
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
            AnalyzeGroupHeading(title: title, count: items.count)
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
        }
    }
}
