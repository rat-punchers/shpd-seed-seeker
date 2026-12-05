// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct TrinketBand: View {
    let trinkets: SeedReportDocument.Trinkets
    let selected: String?
    let onSelect: (String?) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Catalyst offers").font(.headline)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    offerChip(id: "none", title: "No Trinket", sprite: nil, matched: false)
                    ForEach(trinkets.offers) { offer in
                        offerChip(id: offer.id, title: offer.name, sprite: offer.spriteIndex,
                                  matched: offer.matched)
                    }
                }
            }
            if let timing = trinkets.timing, timing.catalystDepth > 0 {
                Text("Catalyst on floor \(timing.catalystDepth) · first effect floor \(timing.firstEffectiveDepth)")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private func offerChip(id: String, title: String, sprite: Int?, matched: Bool) -> some View {
        let on = (selected ?? "none") == id
        return Button {
            onSelect(id == "none" ? "none" : id)
        } label: {
            HStack(spacing: 6) {
                if let item = ItemCatalog.findById(id) {
                    ItemSpriteView(item: item, pointSize: 18)
                } else if sprite != nil {
                    Image(systemName: "sparkles")
                }
                Text(title)
                    .font(.caption.weight(.semibold))
                    .lineLimit(1)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .background(
                RoundedRectangle(cornerRadius: 10)
                    .fill(on ? AppTheme.accent.opacity(0.28) : AppTheme.raised)
            )
            .overlay(alignment: .topTrailing) {
                if matched {
                    Circle().fill(AppTheme.softGreen).frame(width: 7, height: 7).offset(x: 2, y: -2)
                }
            }
        }
        .buttonStyle(.plain)
    }
}

struct IdentitiesPanel: View {
    let identities: SeedReportDocument.Identities

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Identities").font(.headline)
            identityRow("Scrolls", identities.scrolls)
            identityRow("Potions", identities.potions)
            identityRow("Rings", identities.rings)
        }
        .padding(12)
        .background(AppTheme.surface, in: RoundedRectangle(cornerRadius: 12))
    }

    private func identityRow(_ title: String, _ items: [SeedReportDocument.Identity]) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(title).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(items) { item in
                        VStack(spacing: 2) {
                            if let catalog = ItemCatalog.findById(
                                item.name.lowercased().replacingOccurrences(of: " ", with: "_")
                            ) {
                                ItemSpriteView(item: catalog, pointSize: 20)
                            } else {
                                Image(systemName: "questionmark.square")
                            }
                            Text(item.appearance)
                                .font(.caption2)
                                .lineLimit(1)
                        }
                        .frame(width: 64)
                    }
                }
            }
        }
    }
}

struct QuestCards: View {
    let quests: [SeedReportDocument.Quest]
    let report: SeedReportDocument

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Quests").font(.headline)
            ForEach(quests) { quest in
                VStack(alignment: .leading, spacing: 4) {
                    Text("\(AnalyzeReportHelpers.questTitle(quest.quest)) · floor \(quest.depth)")
                        .font(.subheadline.weight(.semibold))
                    Text(quest.variant.replacingOccurrences(of: "_", with: " ").capitalized)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    if report.hasSection("questRewardSlots"), let slots = quest.slots, !slots.isEmpty {
                        Text(slots.map { "\($0.item) +\($0.level)" }.joined(separator: " · "))
                            .font(.caption2)
                            .foregroundStyle(AppTheme.teal)
                    }
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(AppTheme.raised, in: RoundedRectangle(cornerRadius: 10))
            }
        }
    }
}

struct DescentRail: View {
    let report: SeedReportDocument
    let onOpenMap: (Int, Int) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Descent").font(.headline)
            ForEach(report.floors) { floor in
                FloorSection(floor: floor, report: report, onOpenMap: onOpenMap)
            }
        }
    }
}

private struct FloorSection: View {
    let floor: SeedReportDocument.Floor
    let report: SeedReportDocument
    let onOpenMap: (Int, Int) -> Void

    private var groups: AnalyzeReportHelpers.FloorGroups {
        AnalyzeReportHelpers.floorGroups(floor, quests: report.quests ?? [])
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("Floor \(floor.depth)").font(.subheadline.weight(.bold))
                if let feeling = AnalyzeReportHelpers.feelingLabel(floor.feeling) {
                    Text(feeling).font(.caption2).foregroundStyle(.secondary)
                }
                Spacer()
                if EngineInfo.shared.levelMapDepths.contains(floor.depth) {
                    Button("Map") { onOpenMap(floor.depth, 0) }
                        .font(.caption.weight(.semibold))
                }
            }
            itemGroup("Notable", groups.notable)
            itemGroup("Other", groups.other)
            itemGroup("Shop", groups.shop)
            if report.hasSection("branches") {
                ForEach(floor.branches) { branch in
                    Button {
                        onOpenMap(floor.depth, branch.branch)
                    } label: {
                        Label(AnalyzeReportHelpers.branchLabel(branch.kind), systemImage: "arrow.branch")
                            .font(.caption.weight(.semibold))
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(AppTheme.teal)
                }
            }
        }
        .padding(12)
        .background(AppTheme.surface, in: RoundedRectangle(cornerRadius: 12))
    }

    @ViewBuilder
    private func itemGroup(_ title: String, _ items: [SeedReportDocument.Item]) -> some View {
        if !items.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(.caption2.weight(.semibold)).foregroundStyle(.secondary)
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 72), spacing: 6)], alignment: .leading, spacing: 6) {
                    ForEach(items, id: \.listID) { item in
                        ReportItemChip(item: item)
                    }
                }
            }
        }
    }
}

private struct ReportItemChip: View {
    let item: SeedReportDocument.Item

    var body: some View {
        VStack(spacing: 2) {
            if let catalog = ItemCatalog.findById(item.id) {
                ItemSpriteView(item: catalog, pointSize: 22)
                    .opacity(item.excluded ? 0.35 : 1)
            } else {
                Image(systemName: "square.dashed")
            }
            Text(label)
                .font(.caption2)
                .lineLimit(2)
                .multilineTextAlignment(.center)
        }
        .frame(minHeight: 52)
        .padding(4)
        .background(
            RoundedRectangle(cornerRadius: 8)
                .strokeBorder(item.matched ? AppTheme.accent : .clear, lineWidth: 1.5)
        )
        .accessibilityLabel(item.name)
    }

    private var label: String {
        var text = item.name
        if item.upgrade > 0 { text += " +\(item.upgrade)" }
        if item.cursed { text += " †" }
        return text
    }
}
