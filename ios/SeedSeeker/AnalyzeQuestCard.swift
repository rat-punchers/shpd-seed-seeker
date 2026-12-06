// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Inline per-floor quest card matching `web-v2`'s `QuestCard`:
/// animated quest giver & target sprites from `LevelMapAssetStore`, reward
/// summary + Wandmaker/Imp distribution sheet button, rewards grid, Imp vault
/// treasure, and quest branch map launcher.
struct AnalyzeQuestCard: View {
    let quest: SeedReportDocument.Quest
    let items: AnalyzeReportHelpers.QuestItemGroups
    let branch: SeedReportDocument.Branch?
    let ringGems: RingGems?
    let onOpenBranch: (Int) -> Void
    let onInspect: (AnalyzeDetailTarget) -> Void
    let onShowDistribution: () -> Void

    private var isImp: Bool { quest.quest == "imp" }
    private var hasDistribution: Bool {
        guard let slots = quest.slots, !slots.isEmpty else { return false }
        return quest.quest == "wandmaker" || quest.quest == "imp"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            header
            Divider().overlay(Color.white.opacity(0.08))
            rewardsHeading
            if !items.rewards.isEmpty {
                AnalyzeItemGrid(items: items.rewards, ringGems: ringGems) { item in
                    onInspect(.item(item, ringGems: ringGems))
                }
            }
            if isImp && !items.vaultTreasure.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 6) {
                        Text("Vault treasure")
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
        .background {
            ZStack(alignment: .leading) {
                AppTheme.raised
                AppTheme.accent.opacity(0.08)
                AppTheme.accent.frame(width: 4)
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .overlay {
            RoundedRectangle(cornerRadius: 12)
                .strokeBorder(AppTheme.accent.opacity(0.28), lineWidth: 1)
        }
    }

    private var header: some View {
        HStack(alignment: .center, spacing: 10) {
            if let npc = AnalyzeArt.questNPCs[quest.quest] {
                AnalyzeFilmSprite(spec: npc, scale: 2)
                    .frame(width: 34, height: 34)
                    .background(AppTheme.surface, in: RoundedRectangle(cornerRadius: 8))
            }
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
                    Label(AnalyzeReportHelpers.branchLabel(branch.kind), systemImage: "arrow.branch")
                        .font(.caption.weight(.semibold))
                }
                .buttonStyle(.glass)
                .controlSize(.small)
                .tint(AppTheme.teal)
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
                    ReportSpriteView(spriteIndex: AnalyzeArt.impStatueSpriteIndex, icon: nil, pointSize: 18)
                    Text("Obsidian statuette")
                        .font(.caption.weight(.medium))
                        .foregroundStyle(.secondary)
                    Image(systemName: "info.circle")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
            .buttonStyle(.plain)
        } else if quest.quest == "ghost", let mob = AnalyzeArt.ghostTargets[quest.variant] {
            HStack(spacing: 6) {
                AnalyzeFilmSprite(spec: mob, scale: 1.4)
                Text(AnalyzeReportHelpers.humanize(quest.variant))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        } else if quest.quest == "blacksmith", let mob = AnalyzeArt.blacksmithTargets[quest.variant] {
            HStack(spacing: 6) {
                AnalyzeFilmSprite(spec: mob, scale: 1.4)
                Text(quest.variant == "gnoll" ? "Gnoll geomancer" : "Crystal guardian")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        } else if quest.quest == "wandmaker", let sprite = AnalyzeArt.wandmakerItems[quest.variant] {
            HStack(spacing: 6) {
                ReportSpriteView(spriteIndex: sprite, icon: nil, pointSize: 18)
                Text(AnalyzeReportHelpers.itemDisplayName(quest.variant))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        } else {
            Text(AnalyzeReportHelpers.humanize(quest.variant))
                .font(.caption)
                .foregroundStyle(.secondary)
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
            if hasDistribution {
                Button(action: onShowDistribution) {
                    Image(systemName: "info.circle")
                        .font(.subheadline)
                        .foregroundStyle(AppTheme.teal)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(isImp ? "Per-slot reward outlook" : "Wand reward outlook")
            }
        }
    }
}
