// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct AnalyzeQuestCard: View {
    let quest: SeedReportDocument.Quest
    let items: AnalyzeReportHelpers.QuestItemGroups
    let branch: SeedReportDocument.Branch?
    let ringGems: RingGems?
    let onOpenBranch: (Int) -> Void
    let onInspect: (AnalyzeDetailTarget) -> Void

    private var isImp: Bool { quest.quest == "imp" }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            header
            Divider()
            rewardsHeading
            if !items.rewards.isEmpty {
                AnalyzeItemGrid(items: items.rewards, ringGems: ringGems) { item in
                    onInspect(.item(item, ringGems: ringGems))
                }
            }
            if isImp && !items.vaultTreasure.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 6) {
                        Text("Treasure")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(.secondary)
                        Text("\(items.vaultTreasure.count)")
                            .font(.caption2.monospacedDigit())
                            .foregroundStyle(.tertiary)
                    }
                    AnalyzeItemGrid(items: items.vaultTreasure, ringGems: ringGems) { item in
                        onInspect(.item(item, ringGems: ringGems))
                    }
                }
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(AppTheme.surface, in: .rect(cornerRadius: 14))
    }

    private var header: some View {
        HStack(alignment: .center, spacing: 10) {
            VStack(alignment: .leading, spacing: 3) {
                Text(AnalyzeReportHelpers.questTitle(quest.quest))
                    .font(.subheadline.weight(.bold))
                targetView
            }
            Spacer(minLength: 4)
            if let branch {
                Button {
                    onOpenBranch(branch.branch)
                } label: {
                    Text(AnalyzeReportHelpers.branchLabel(branch.kind))
                        .font(.caption.weight(.semibold))
                }
                .buttonStyle(.borderless)
                .controlSize(.small)
                .tint(AppTheme.accent)
            }
        }
    }

    @ViewBuilder
    private var targetView: some View {
        if isImp {
            Button {
                onInspect(.impStatue)
            } label: {
                HStack(spacing: 6) {
                    ReportSpriteView(spriteIndex: 474, icon: nil, pointSize: 18)
                    Text("Obsidian statuette")
                        .font(.caption.weight(.medium))
                        .foregroundStyle(.secondary)
                    Image(systemName: "info.circle")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
            .buttonStyle(.plain)
        } else {
            let target = switch (quest.quest, quest.variant) {
            case ("blacksmith", "gnoll"): "Gnoll geomancer"
            case ("blacksmith", "crystal"): "Crystal guardian"
            case ("wandmaker", _): AnalyzeReportHelpers.itemDisplayName(quest.variant)
            default: AnalyzeReportHelpers.humanize(quest.variant)
            }
            Text(target).font(.caption).foregroundStyle(.secondary)
        }
    }

    private var rewardsHeading: some View {
        let rewards = quest.rewards
        let favor = rewards.favorRequirement.map { " at \($0) favor" } ?? ""
        let detail = isImp
            ? "\(rewards.optionCount) options"
            : "choose \(rewards.selectedCount) of \(rewards.optionCount)\(favor)"
        return HStack(spacing: 6) {
            Text(isImp ? "Final room rewards" : "Rewards")
                .font(.caption.weight(.semibold))
            Text(detail)
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }
}
