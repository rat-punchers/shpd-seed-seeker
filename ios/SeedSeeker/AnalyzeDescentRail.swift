// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Horizontal region-colored floor jump strip matching the web app's `DescentRail`:
/// boss skull on 5/10/15/20/25, quest square marker, depth number, and 0–3 notable pips.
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
                    .padding(.vertical, 6)
                }
                .onChange(of: activeDepth) { _, depth in
                    guard let target = depth ?? report.floors.first?.depth else { return }
                    withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) {
                        proxy.scrollTo(target, anchor: .center)
                    }
                }
            }
        }
        .background(AppTheme.surface)
        .overlay(alignment: .bottom) { Divider() }
    }

    private func floorCell(_ floor: SeedReportDocument.Floor) -> some View {
        let color = AnalyzeArt.regionColor(for: floor.depth)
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
            VStack(spacing: 2) {
                Group {
                    if isBoss {
                        Image(systemName: "flame.fill")
                            .font(.system(size: 8, weight: .bold))
                            .foregroundStyle(AppTheme.curse)
                    } else if hasQuest {
                        RoundedRectangle(cornerRadius: 1.5)
                            .fill(AppTheme.seed)
                            .frame(width: 6, height: 6)
                    } else {
                        Color.clear.frame(width: 6, height: 6)
                    }
                }
                .frame(height: 9)

                Text("\(floor.depth)")
                    .font(.system(.subheadline, design: .rounded, weight: .bold))
                    .foregroundStyle(.primary)

                HStack(spacing: 2) {
                    ForEach(0..<pips, id: \.self) { _ in
                        Circle().fill(AppTheme.accent).frame(width: 3.5, height: 3.5)
                    }
                }
                .frame(height: 5)
            }
            .frame(minWidth: 44, minHeight: 46)
            .background(color.opacity(isActive ? 0.34 : 0.16), in: RoundedRectangle(cornerRadius: 12))
            .overlay {
                RoundedRectangle(cornerRadius: 12)
                    .strokeBorder(isActive ? color : color.opacity(0.3), lineWidth: isActive ? 1.5 : 0.75)
            }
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
        var parts = ["Floor \(floor.depth)", AnalyzeArt.regionName(for: floor.depth)]
        if isBoss { parts.append("boss floor") }
        if hasQuest { parts.append("quest") }
        if notable > 0 { parts.append("\(notable) notable") }
        return parts.joined(separator: ", ")
    }
}
