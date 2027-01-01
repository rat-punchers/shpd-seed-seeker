// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Compact report summary rendered in the Shortcuts popup without opening the app.
struct QuickAnalyzeSummary: Sendable {
    struct Highlight: Identifiable, Sendable {
        let id: String
        let depth: Int
        let title: String
        let detail: String
    }

    let seedCode: String
    let trinketLine: String?
    let highlights: [Highlight]
    let quests: [String]
    let spokenDialog: String

    static func build(from report: SeedReportDocument) -> QuickAnalyzeSummary {
        let code = report.seed.code

        let trinketLine: String? = {
            guard report.hasSection("trinketOffers"), let offers = report.trinkets?.offers, !offers.isEmpty else {
                return nil
            }
            let names = offers.map(\.name).joined(separator: ", ")
            if let depth = report.trinkets?.timing?.selectionDepth {
                return "F\(depth): \(names)"
            }
            return names
        }()

        var highlights: [Highlight] = []
        let allQuests = report.hasSection("quests") ? (report.quests ?? []) : []
        for floor in report.floors where floor.depth <= 10 {
            let groups = AnalyzeReportHelpers.floorGroups(floor, quests: allQuests)
            for item in groups.notable {
                if ["potion", "scroll", "stone", "consumable"].contains(item.category) { continue }
                let parts = AnalyzeReportHelpers.itemTitleParts(item)
                let title = [parts.prefix ?? "", parts.name, parts.suffix ?? "", parts.upgrade.map { " \($0)" } ?? ""]
                    .joined()
                highlights.append(Highlight(
                    id: "\(floor.depth)-\(item.id)-\(highlights.count)",
                    depth: floor.depth,
                    title: title,
                    detail: AnalyzeReportHelpers.sourceLabel(item.source)
                ))
                if highlights.count >= 6 { break }
            }
            if highlights.count >= 6 { break }
        }

        let quests: [String] = allQuests.prefix(4).map { quest in
            let who = AnalyzeReportHelpers.questTitle(quest.quest)
            let variant = quest.variant.isEmpty ? "" : " · \(AnalyzeReportHelpers.humanize(quest.variant))"
            return "F\(quest.depth) \(who)\(variant)"
        }

        var spokenParts = ["Seed \(code)."]
        if let first = highlights.first {
            spokenParts.append("Early highlight: \(first.title) on floor \(first.depth).")
        }
        if let trinketLine {
            spokenParts.append("Catalyst \(trinketLine).")
        }

        return QuickAnalyzeSummary(
            seedCode: code,
            trinketLine: trinketLine,
            highlights: highlights,
            quests: quests,
            spokenDialog: spokenParts.joined(separator: " ")
        )
    }
}

/// Shortcuts renders snippets outside the app, in either system appearance.
struct QuickAnalyzeSnippetView: View {
    let summary: QuickAnalyzeSummary?
    var errorMessage: String = "No dungeon seed found. Make sure the hero stats window is visible."

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let summary {
                ViewThatFits(in: .horizontal) {
                    HStack { code(summary).fixedSize(); Spacer(); version.fixedSize() }
                    VStack(alignment: .leading, spacing: 4) { code(summary); version }
                }
                if let line = summary.trinketLine {
                    Label {
                        Text(line).font(.subheadline).fixedSize(horizontal: false, vertical: true)
                    } icon: {
                        Image(systemName: "flask.fill").foregroundStyle(.teal)
                    }
                    .accessibilityLabel("Catalyst, \(line)")
                }
                if !summary.highlights.isEmpty {
                    Divider()
                    Label("Early finds", systemImage: "sparkles").font(.subheadline.bold())
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(summary.highlights) { item in
                            highlight(item)
                        }
                    }
                }
                if !summary.quests.isEmpty {
                    Divider()
                    Label("Quests", systemImage: "scroll").font(.subheadline.bold())
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(summary.quests, id: \.self) { line in
                            Text(line).font(.caption).fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
            } else {
                Label("Can’t read this seed", systemImage: "text.viewfinder").font(.headline)
                Text(errorMessage).font(.subheadline).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func code(_ summary: QuickAnalyzeSummary) -> some View {
        Text(summary.seedCode)
            .font(.title3.monospaced().bold())
            .accessibilityAddTraits(.isHeader)
    }

    private var version: some View {
        Text("SHPD v\(EngineInfo.shared.shpdVersion)")
            .font(.caption2.monospaced()).foregroundStyle(.secondary)
    }

    private func highlight(_ item: QuickAnalyzeSummary.Highlight) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text("F\(item.depth)").font(.caption.monospacedDigit().bold())
                .padding(.horizontal, 6).padding(.vertical, 3)
                .background(.teal.opacity(0.15), in: .capsule)
                .fixedSize()
            let name = Text(item.title).font(.caption.weight(.semibold))
            let origin = Text(item.detail).font(.caption2).foregroundStyle(.secondary)
            ViewThatFits(in: .horizontal) {
                HStack { name.fixedSize(); Spacer(minLength: 6); origin.fixedSize() }
                VStack(alignment: .leading, spacing: 2) { name; origin }
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Floor \(item.depth), \(item.title), \(item.detail)")
    }
}
