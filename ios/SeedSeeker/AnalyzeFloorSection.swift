// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// One floor's pinned banner and content section inside `SeedReportView`.
struct AnalyzeFloorSection<TrinketContent: View>: View {
    let floor: SeedReportDocument.Floor
    let report: SeedReportDocument
    let ringGems: RingGems?
    let heldTrinket: SeedReportDocument.ItemRef?
    let onJumpToTrinket: () -> Void
    let onOpenMap: (Int, Int, String?) -> Void
    let onInspect: (AnalyzeDetailTarget) -> Void
    let onShowDistribution: (SeedReportDocument.Quest) -> Void
    let onBannerMinYChange: (CGFloat) -> Void
    var onContentMinYChange: (CGFloat) -> Void = { _ in }
    let onBannerDisappear: () -> Void
    @ViewBuilder let inlineTrinketContent: () -> TrinketContent

    var body: some View {
        let allQuests = report.hasSection("quests") ? (report.quests ?? []) : []
        let quests = allQuests.filter { $0.depth == floor.depth }
        let groups = AnalyzeReportHelpers.floorGroups(floor, quests: allQuests)
        let matchedBranchIDs = Set(
            quests.compactMap { AnalyzeReportHelpers.matchingBranch(for: $0, on: floor)?.branch }
        )
        let extraBranches = report.hasSection("branches")
            ? floor.branches.filter { !matchedBranchIDs.contains($0.branch) }
            : []

        Section {
            VStack(alignment: .leading, spacing: 12) {
                inlineTrinketContent()
                ForEach(quests) { quest in
                    let branch = report.hasSection("branches")
                        ? AnalyzeReportHelpers.matchingBranch(for: quest, on: floor)
                        : nil
                    AnalyzeQuestCard(
                        quest: quest,
                        items: AnalyzeReportHelpers.questItems(for: quest, on: floor),
                        branch: branch,
                        ringGems: ringGems,
                        onOpenBranch: { branchID in
                            onOpenMap(
                                floor.depth,
                                branchID,
                                branch.map { AnalyzeReportHelpers.branchLabel($0.kind) }
                            )
                        },
                        onInspect: onInspect,
                        onShowDistribution: { onShowDistribution(quest) }
                    )
                }
                AnalyzeFloorItemSections(groups: groups, ringGems: ringGems) { item in
                    onInspect(.item(item, ringGems: ringGems))
                }
                ForEach(extraBranches) { branch in
                    Button {
                        onOpenMap(
                            floor.depth,
                            branch.branch,
                            AnalyzeReportHelpers.branchLabel(branch.kind)
                        )
                    } label: {
                        Label(AnalyzeReportHelpers.branchLabel(branch.kind), systemImage: "arrow.branch")
                            .font(.caption.weight(.semibold))
                    }
                    .buttonStyle(.glass)
                    .controlSize(.small)
                    .tint(AppTheme.teal)
                }
            }
            .padding(.top, 8)
            .padding(.bottom, 14)
            .onGeometryChange(for: CGFloat.self) { geo in
                geo.frame(in: .scrollView(axis: .vertical)).minY
            } action: { minY in
                onContentMinYChange(minY)
            }
        } header: {
            AnalyzeFloorBanner(
                floor: floor,
                report: report,
                heldTrinket: heldTrinket,
                onJumpToTrinket: onJumpToTrinket,
                onOpenMap: { onOpenMap(floor.depth, 0, nil) }
            )
            .onGeometryChange(for: CGFloat.self) { geo in
                geo.frame(in: .scrollView(axis: .vertical)).minY
            } action: { minY in
                onBannerMinYChange(minY)
            }
            .onDisappear {
                onBannerDisappear()
            }
        }
    }
}
