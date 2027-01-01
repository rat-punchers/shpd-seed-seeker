// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// The selected floor stays visible as the report scrolls.
struct AnalyzeDescentRail: View {
    let report: SeedReportDocument
    let activeDepth: Int?
    let onOverview: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let onJump: (Int) -> Void

    private static let bossDepths: Set<Int> = [5, 10, 15, 20, 25]

    private var questDepths: Set<Int> {
        guard report.hasSection("quests") else { return [] }
        return Set((report.quests ?? []).map(\.depth))
    }

    var body: some View {
        HStack(spacing: 0) {
            Button(action: onOverview) {
                Image(systemName: "arrow.up.to.line")
                    .font(.body.bold())
                    .frame(width: 44, height: 44)
            }
            .accessibilityLabel("Back to seed overview")
            .padding(.leading, 6)
            ScrollViewReader { proxy in
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 5) {
                        ForEach(report.floors) { floor in
                            floorCell(floor).id(floor.depth)
                        }
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                }
                .scrollEdgeEffectHidden(for: .vertical)
                .onChange(of: activeDepth) { _, depth in
                    guard let target = depth ?? report.floors.first?.depth else { return }
                    withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) {
                        proxy.scrollTo(target, anchor: .center)
                    }
                }
            }
        }
        .background { AppTheme.background }
        .overlay(alignment: .bottom) { Divider() }
    }

    private func floorCell(_ floor: SeedReportDocument.Floor) -> some View {
        let isBoss = Self.bossDepths.contains(floor.depth)
        let hasQuest = questDepths.contains(floor.depth)
        let notableCount = AnalyzeReportHelpers.floorGroups(
            floor, quests: report.hasSection("quests") ? (report.quests ?? []) : []
        ).notable.count
        let pips = min(3, notableCount)
        let isActive = activeDepth == floor.depth

        return Button {
            onJump(floor.depth)
        } label: {
            VStack(spacing: 3) {
                Text("\(floor.depth)").font(.body.monospacedDigit().weight(isActive ? .bold : .medium))
                HStack(spacing: 2) {
                    if isBoss { Image(systemName: "flag.fill").font(.system(size: 8)) }
                    if hasQuest { Rectangle().frame(width: 5, height: 5) }
                    ForEach(0..<pips, id: \.self) { _ in Circle().frame(width: 3.5, height: 3.5) }
                }
                .foregroundStyle(isActive ? AppTheme.onAccent : AppTheme.accent)
                .frame(height: 8)
            }
            .foregroundStyle(isActive ? AppTheme.onAccent : Color.primary)
            .frame(minWidth: 44, minHeight: 44)
            .background(isActive ? AppTheme.accent : .clear, in: .rect(cornerRadius: 12))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isActive ? .isSelected : [])
        .accessibilityLabel(accessibilityLabel(for: floor, isBoss: isBoss, hasQuest: hasQuest, notable: notableCount))
    }

    private func accessibilityLabel(
        for floor: SeedReportDocument.Floor,
        isBoss: Bool,
        hasQuest: Bool,
        notable: Int
    ) -> String {
        var parts = ["Floor \(floor.depth)", DungeonRegion.regionName(for: floor.depth)]
        if isBoss { parts.append("boss floor") }
        if hasQuest { parts.append("quest") }
        if notable > 0 { parts.append("\(notable) notable") }
        return parts.joined(separator: ", ")
    }
}
