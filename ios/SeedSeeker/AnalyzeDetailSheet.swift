// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

enum AnalyzeDetailTarget: Identifiable {
    case item(SeedReportDocument.Item, ringGems: RingGems?)
    case identity(SeedReportDocument.Identity)
    case trinket(SeedReportDocument.ItemRef, stepNote: String?)
    case impStatue

    var id: String {
        switch self {
        case .item(let item, _): "item-\(item.listID)-\(item.cursed)-\(item.effect?.name ?? "")"
        case .identity(let entry): "identity-\(entry.name)-\(entry.appearance)"
        case .trinket(let ref, let note): "trinket-\(ref.id)-\(note ?? "")"
        case .impStatue: "imp-statue"
        }
    }
}

/// Native iOS inspection sheet for floor items, identities, trinkets, and the
/// Imp's obsidian statuette, paralleling the web app's `ItemDetail` / `TrinketDetail`.
struct AnalyzeDetailSheet: View {
    let target: AnalyzeDetailTarget
    @Environment(\.dismiss) private var dismiss

    private var heading: String {
        switch target {
        case .item(let item, _): "Floor \(item.depth)"
        case .identity: "Identity"
        case .trinket: "Trinket"
        case .impStatue: "Quest item"
        }
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    switch target {
                    case .item(let item, let ringGems):
                        itemBody(item, ringGems: ringGems)
                    case .identity(let entry):
                        identityBody(entry)
                    case .trinket(let ref, let stepNote):
                        trinketBody(ref, stepNote: stepNote)
                    case .impStatue:
                        impStatueBody
                    }
                }
                .textSelection(.enabled)
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .background(AppTheme.background)
            .navigationTitle(heading).navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
        .presentationBackground(AppTheme.background)
        .presentationDetents([.medium, .large])
    }

    @ViewBuilder
    private func itemBody(_ item: SeedReportDocument.Item, ringGems: RingGems?) -> some View {
        let parts = AnalyzeReportHelpers.itemTitleParts(item)
        let effectColor: Color = {
            if let effect = item.effect {
                if effect.kind == "curse" { return AppTheme.curse }
                if let glow = effectGlow(effect.name) { return AppTheme.glowDisplayColor(glow) }
            }
            return .primary
        }()
        HStack(alignment: .center, spacing: 14) {
            AnalyzeItemSpriteView(item: item, ringGems: ringGems, pointSize: 50)
                .padding(8)
                .background(AppTheme.raised, in: RoundedRectangle(cornerRadius: 16))
            VStack(alignment: .leading, spacing: 4) {
                styledTitle(parts: parts, effectColor: effectColor, level: item.displayedUpgrade)
                Text(AnalyzeReportHelpers.humanize(item.category))
                    .font(.caption).foregroundStyle(Color.white.opacity(0.83))
            }
        }
        itemBadges(item)
        if let description = item.description, !description.isEmpty {
            Text(description)
                .font(.subheadline)
                .foregroundStyle(Color.white.opacity(0.83))
                .fixedSize(horizontal: false, vertical: true)
        }
        sectionBox("Where to find") {
            Text(AnalyzeReportHelpers.itemLocation(item))
                .font(.subheadline)
            if case .scenarios = item.accessibility {
                Text("Reachable only in some of the run’s choice scenarios.")
                    .font(.caption)
                    .foregroundStyle(Color.white.opacity(0.83))
            }
        }
        if let lines = rangeNotes(item.ranges), !lines.isEmpty {
            sectionBox("Not fixed by the seed") {
                ForEach(lines, id: \.self) { line in
                    Text(line).font(.caption).foregroundStyle(Color.white.opacity(0.83))
                }
            }
        }
    }

    @ViewBuilder
    private func styledTitle(
        parts: AnalyzeReportHelpers.ItemTitleParts,
        effectColor: Color,
        level: Int
    ) -> some View {
        let prefixText = parts.prefix.map { Text($0).foregroundStyle(effectColor) } ?? Text("")
        let nameText = Text(parts.name)
        let suffixText = parts.suffix.map { Text($0).foregroundStyle(effectColor) } ?? Text("")
        let upgradeText = parts.upgrade.map {
            Text(" \($0)").foregroundStyle(level < 0 ? AppTheme.curse : AppTheme.upgrade)
        } ?? Text("")
        Text("\(prefixText)\(nameText)\(suffixText)\(upgradeText)")
            .font(.headline)
            .fixedSize(horizontal: false, vertical: true)
    }

    @ViewBuilder
    private func itemBadges(_ item: SeedReportDocument.Item) -> some View {
        let pills = buildItemPills(item)
        if !pills.isEmpty {
            RequirementsFlowLayout(spacing: 6) {
                ForEach(pills, id: \.title) { pill in
                    Text(pill.title)
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(pill.color)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(Capsule().fill(pill.color.opacity(0.18)))
                }
            }
        }
    }

    private func buildItemPills(_ item: SeedReportDocument.Item) -> [(title: String, color: Color)] {
        var result: [(String, Color)] = []
        if item.matched { result.append(("Matches the query", AppTheme.accent)) }
        if item.cursed { result.append(("Cursed", AppTheme.curse)) }
        if item.resinDonor { result.append(("Resin donor", AppTheme.teal)) }
        if item.excluded { result.append(("Excluded", .secondary)) }
        if item.prediction == "variable" { result.append(("Varies with play", .orange)) }
        return result
    }

    private func rangeNotes(_ ranges: SeedReportDocument.Ranges?) -> [String]? {
        guard let ranges else { return nil }
        var lines: [String] = []
        if let level = ranges.level, level.min != level.max {
            lines.append("Starts between +\(level.min) to +\(level.max).")
        }
        if let tier = ranges.tier, tier.min != tier.max {
            lines.append("Tier ranges from T\(tier.min) to T\(tier.max).")
        }
        if let quantity = ranges.quantity, quantity.min != quantity.max {
            lines.append("Stack size ranges from \(quantity.min) to \(quantity.max).")
        }
        return lines
    }

    @ViewBuilder
    private func identityBody(_ entry: SeedReportDocument.Identity) -> some View {
        HStack(alignment: .center, spacing: 14) {
            ReportSpriteView(spriteIndex: entry.spriteIndex, icon: entry.icon, pointSize: 50)
                .padding(8)
                .background(AppTheme.raised, in: RoundedRectangle(cornerRadius: 16))
            VStack(alignment: .leading, spacing: 6) {
                Text(entry.name).font(.headline)
                Text(entry.appearance)
                    .font(.caption.monospaced().weight(.semibold))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                    .background(Capsule().fill(AppTheme.raised))
            }
        }
        if let description = entry.description, !description.isEmpty {
            Text(description)
                .font(.subheadline)
                .foregroundStyle(Color.white.opacity(0.83))
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    @ViewBuilder
    private func trinketBody(_ ref: SeedReportDocument.ItemRef, stepNote: String?) -> some View {
        HStack(alignment: .center, spacing: 14) {
            Group {
                if let item = ItemCatalog.findById(ref.id) {
                    ItemSpriteView(item: item, pointSize: 50)
                } else {
                    ReportSpriteView(spriteIndex: ref.spriteIndex, icon: nil, pointSize: 50)
                }
            }
            .padding(8)
            .background(AppTheme.raised, in: RoundedRectangle(cornerRadius: 16))
            VStack(alignment: .leading, spacing: 4) {
                Text(ref.name).font(.headline)
                if let stepNote {
                    Text(stepNote).font(.caption).foregroundStyle(Color.white.opacity(0.83))
                }
                if ref.matched {
                    Text("Used by the query")
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(AppTheme.accent)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Capsule().fill(AppTheme.accent.opacity(0.18)))
                }
            }
        }
        if let description = ref.description, !description.isEmpty {
            Text(description)
                .font(.subheadline)
                .foregroundStyle(Color.white.opacity(0.83))
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private var impStatueBody: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 14) {
                ReportSpriteView(spriteIndex: AnalyzeArt.impStatueSpriteIndex, icon: nil, pointSize: 50)
                    .padding(8)
                    .background(AppTheme.raised, in: RoundedRectangle(cornerRadius: 16))
                Text("Obsidian statuette").font(.headline)
            }
            Text("A small jet-black statue carved out of obsidian. It resembles the Imp who sent you down here, it even has their glowing green eyes. There is an inscription on the base of the statue in a language you've never seen before.")
                .font(.subheadline)
                .foregroundStyle(Color.white.opacity(0.83))
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func sectionBox<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Label(title, systemImage: title == "Where to find" ? "mappin.and.ellipse" : "dice")
                .font(.subheadline.bold()).foregroundStyle(AppTheme.seed)
            content()
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(AppTheme.surface, in: RoundedRectangle(cornerRadius: 16))
    }
}
