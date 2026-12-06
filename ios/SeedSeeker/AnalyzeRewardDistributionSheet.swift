// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Native sheet showing Wandmaker or Imp per-slot deck-drift candidate outlook,
/// matching `WandmakerRewardDistribution.tsx` and `ImpRewardDistribution.tsx`.
struct AnalyzeRewardDistributionSheet: View {
    let quest: SeedReportDocument.Quest
    let ringGems: RingGems?
    @Environment(\.dismiss) private var dismiss

    private var slots: [SeedReportDocument.RewardSlot] { quest.slots ?? [] }
    private var isImp: Bool { quest.quest == "imp" }

    private var driftWindow: Int {
        slots.flatMap { ($0.candidates ?? []).flatMap(\.drifts) }
            .map { abs($0) }
            .max() ?? 0
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    ForEach(descriptions, id: \.self) { text in
                        Text(text)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    ForEach(slots) { slot in
                        Divider().overlay(Color.white.opacity(0.08))
                        slotSection(slot)
                    }
                }
                .padding(20)
            }
            .background(AppTheme.background)
            .navigationTitle(isImp ? "Per-slot outlook" : "Wand reward outlook")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }

    private var descriptions: [String] {
        if isImp {
            let total = quest.totalUpgradeValue.map { ", \($0) upgrades across the six options" } ?? ""
            let pinnedNote = (quest.upgradesPinned ?? true)
                ? "The upgrades and enchantments are fixed by the seed\(total). Every class in a category costs the same randomness, so a shift changes which item a slot holds, never its +N."
                : "Upgrades are fixed by the seed unless the artifact slot lands on the Unstable Spellbook, which is reachable here: it consumes extra randomness and shifts every later +N and enchantment."
            return [
                "Each category draws in a fixed order set by the seed, so earlier play only changes which index the Imp lands on. These shares cover a ±\(driftWindow) shift either way: they measure how stable a slot is, not how often players see it. Unchanged gameplay gets the seed-draw row.",
                pinnedNote,
            ]
        }
        let wand2Pinned = slots.first(where: { $0.slot == 1 })?.levelPinned ?? true
        return [
            "The two options are ordered. The player keeps one.",
            "Shares are a ±\(driftWindow) index window around the seed draw, a stability measure, not how often players see the wand. The seed-draw row is the no-history pair.",
            "Wand 1's +N is fixed by the seed. " + (wand2Pinned
                ? "Wand 2's +N is fixed across this window."
                : "Wand 2's +N can move when a shifted index rejects a different number of duplicate wands."),
        ]
    }

    @ViewBuilder
    private func slotSection(_ slot: SeedReportDocument.RewardSlot) -> some View {
        let candidates = slot.candidates ?? []
        let fixed = isImp && candidates.isEmpty
        let upgrade: Int = if case .transferUpgrade(let transfer) = slot.levelRule {
            transfer
        } else {
            slot.level
        }
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(slotHeading(slot))
                    .font(.subheadline.weight(.semibold))
                Text("+\(upgrade)")
                    .font(.subheadline.monospacedDigit().weight(.semibold))
                    .foregroundStyle(AppTheme.upgrade)
                if let rule = ruleText(slot.levelRule) {
                    Text("of \(rule)")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
                if fixed {
                    Text("always")
                        .font(.caption2.weight(.semibold))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(Capsule().strokeBorder(Color.white.opacity(0.2)))
                }
            }

            if fixed {
                HStack(spacing: 10) {
                    rewardArt(slot.item)
                    Text(candidateTitle(slot.item, effect: slot.effect))
                        .font(.subheadline)
                    Spacer()
                    Text("100%")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            } else {
                ForEach(candidates) { candidate in
                    candidateRow(candidate, slot: slot)
                }
            }
        }
    }

    private func candidateRow(
        _ candidate: SeedReportDocument.SlotCandidate,
        slot: SeedReportDocument.RewardSlot
    ) -> some View {
        let share = slot.scenarioCount > 0 ? Double(candidate.weight) / Double(slot.scenarioCount) : 0
        let isSeedDraw = candidate.drifts.contains(0)
        return HStack(spacing: 10) {
            rewardArt(candidate.item)
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    Text(candidateTitle(candidate.item, effect: slot.effect))
                        .font(.caption.weight(isSeedDraw ? .semibold : .regular))
                        .lineLimit(1)
                    if isSeedDraw {
                        Text("seed draw")
                            .font(.caption2.weight(.medium))
                            .foregroundStyle(AppTheme.accent)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 1)
                            .background(Capsule().strokeBorder(AppTheme.accent.opacity(0.5)))
                    }
                }
                ProgressView(value: min(1, max(0, share)))
                    .tint(isSeedDraw ? AppTheme.accent : AppTheme.teal)
            }
            VStack(alignment: .trailing, spacing: 2) {
                Text("\(Int((share * 100).rounded()))%")
                    .font(.caption.monospacedDigit().weight(.semibold))
                Text(driftText(candidate.drifts))
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
        }
    }

    @ViewBuilder
    private func rewardArt(_ itemID: String) -> some View {
        Group {
            if let item = ItemCatalog.findById(itemID) {
                ItemSpriteView(item: item, ringGems: ringGems, pointSize: 26)
            } else {
                Image(systemName: "square.dashed")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .frame(width: 36, height: 36)
        .background(AppTheme.raised, in: RoundedRectangle(cornerRadius: 8))
    }

    private func slotHeading(_ slot: SeedReportDocument.RewardSlot) -> String {
        guard isImp else { return "Wand \(slot.slot + 1)" }
        switch slot.role {
        case "artifact": return "Artifact"
        case "ring": return "Ring"
        case "weapon": return "Melee weapon"
        case "missile": return "Missile weapon"
        case "armor": return "Armor"
        case "wand": return "Wand"
        case let other?: return AnalyzeReportHelpers.humanize(other)
        case nil: return "Option \(slot.slot + 1)"
        }
    }

    private func ruleText(_ rule: SeedReportDocument.LevelRule?) -> String? {
        switch rule {
        case .range(let min, let max): "+\(min)…+\(max)"
        case .transferUpgrade(let transfer): "+\(transfer) transferred"
        case nil: nil
        }
    }

    private func candidateTitle(_ itemID: String, effect: String?) -> String {
        let name = AnalyzeReportHelpers.itemDisplayName(itemID)
        if let effect, !effect.isEmpty { return "\(effect) \(name)" }
        return name
    }

    private func driftText(_ drifts: [Int]) -> String {
        drifts.map { drift in
            if drift == 0 { return "seed draw" }
            return drift > 0 ? "+\(drift)" : "−\(abs(drift))"
        }.joined(separator: " / ")
    }
}
