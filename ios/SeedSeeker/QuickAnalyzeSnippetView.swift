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

/// SwiftUI snippet shown inside the iOS Shortcuts overlay when peeking a seed.
struct QuickAnalyzeSnippetView: View {
    let summary: QuickAnalyzeSummary?
    var errorMessage: String = "No dungeon seed found. Make sure the hero stats window is visible."

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let summary {
                HStack(spacing: 8) {
                    Text(summary.seedCode)
                        .font(.headline.monospaced().weight(.bold))
                        .foregroundStyle(AppTheme.seed)
                    Spacer()
                    Text("SHPD v\(EngineInfo.shared.shpdVersion)")
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                }

                if let trinketLine = summary.trinketLine {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Catalyst")
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(.secondary)
                        Text(trinketLine)
                            .font(.caption)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }

                if !summary.highlights.isEmpty {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Early highlights (Floors 1–10)")
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(.secondary)
                        ForEach(summary.highlights) { item in
                            HStack(spacing: 6) {
                                Text("F\(item.depth)")
                                    .font(.caption2.monospaced().weight(.bold))
                                    .foregroundStyle(AppTheme.accent)
                                    .frame(width: 24, alignment: .leading)
                                Text(item.title)
                                    .font(.caption.weight(.medium))
                                    .lineLimit(1)
                                Spacer(minLength: 4)
                                Text(item.detail)
                                    .font(.caption2)
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                        }
                    }
                }

                if !summary.quests.isEmpty {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Quests")
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(.secondary)
                        ForEach(summary.quests, id: \.self) { line in
                            Text(line)
                                .font(.caption2)
                                .lineLimit(1)
                        }
                    }
                }
            } else {
                Label(errorMessage, systemImage: "exclamationmark.triangle")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}
