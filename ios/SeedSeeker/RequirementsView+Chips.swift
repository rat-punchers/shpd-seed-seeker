// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UIKit

extension RequirementsView {
    func boardEntries(blanket: Bool) -> [RequirementBoardEntry] {
        snapshot.section(blanket: blanket)
            .map { RequirementBoardEntry(id: $0.cluster.map { "group-\($0)" } ?? "chip-\($0.anchor)", item: $0) }
    }

    @ViewBuilder func boardEntry(_ item: BoardItem) -> some View {
        if let cluster = item.cluster {
            RequirementsFlowLayout(spacing: 8, fillsWidth: false) {
                ForEach(item.chips) { member in
                    HStack(spacing: 8) {
                        chip(member)
                        // Each member's stack is its own: its ×N sits beside
                        // it and opens that member's "How many" sheet.
                        if let badge = memberCountBadge(member) {
                            Button {
                                showStack(member.key, source: "stack-\(member.key)")
                            } label: {
                                Text(badge.compactText)
                                    .font(.caption.monospaced().weight(.semibold))
                                    .foregroundStyle(AppTheme.seed)
                                    .padding(.horizontal, 12).frame(minHeight: 44)
                                    .glassEffect(.regular.interactive(), in: .capsule)
                            }
                            .buttonStyle(.plain)
                            .matchedTransitionSource(id: "stack-\(member.key)", in: sheetZoom)
                            .background(frameReader(id: "stack-\(member.key)"))
                            .accessibilityLabel("How many")
                        }
                    }
                }
            }
            .padding(8)
            .glassEffect(.regular.tint(AppTheme.seed.opacity(0.10)), in: .rect(cornerRadius: 32))
            .glassEffectID("group-\(cluster)", in: glass)
            .id("group-\(cluster)")
        } else if let member = item.chips.first {
            chip(member)
        }
    }

    /// A cluster member's ×N when it is the member's own "How many" button
    /// beside the chip rather than a tag inside it: while the core offers
    /// the member a count.
    func memberCountBadge(_ chip: BoardChip) -> BoardBadge? {
        guard chip.inCluster, chip.stack.canChangeCount else { return nil }
        return originBadges(chip).count
    }

    /// The badges a chip's place on the board shows: its own, or — while
    /// one of its items is lifted away — what its stack keeps, so the
    /// dimmed chip left behind already reads as the drop will leave it (a
    /// ×3 chip, ×2).
    func originBadges(_ chip: BoardChip) -> BoardBadges {
        chip.shownBadges(lifted: lift?.id == "chip-\(chip.key)")
    }

    func resinChip(_ resin: BoardResinChip) -> some View {
        Button {
            guard lift == nil, Date.now >= suppressEditingUntil,
                  let sheet = RequirementSheet.open(rows: requirements, resin: query.boardResin,
                                                    openResin: true) else { return }
            resinEditor = RequirementsResinPresentation(sheet: sheet, source: "resin")
        } label: {
            resinContent(resin)
                .glassEffect(.regular.tint(.orange.opacity(0.05)).interactive(), in: .capsule)
                .glassEffectID("resin", in: glass)
        }
        .buttonStyle(.plain)
        .matchedTransitionSource(id: "resin", in: sheetZoom)
        .contentShape(.interaction, Capsule())
        .background(frameReader(id: "resin"))
        .opacity(lift?.id == "resin" ? 0.18 : 1)
        .scaleEffect(lift?.id == "resin" ? 0.94 : 1)
        .simultaneousGesture(liftGesture(id: "resin"))
        .accessibilityLabel(resin.description)
        .accessibilityAction(named: Text("Remove requirement"), removeResin)
    }

    func resinContent(_ resin: BoardResinChip) -> some View {
        HStack(spacing: 8) {
            ItemSpriteView(item: CatalogItem(id: "arcane_resin", name: "Arcane Resin", kind: .wand, spriteIndex: 317),
                           pointSize: compactChips ? 23 : 28)
            Text(resin.name)
                .font(compactChips ? .caption.weight(.medium) : .subheadline.weight(.medium))
                .lineLimit(1).minimumScaleFactor(0.85).layoutPriority(-1)
            // The resin it counts (style credit) keeps the seed tint iOS has
            // always drawn every resin tag in. Tags have no hover here; what
            // "Mage +2" means is in the description VoiceOver reads.
            ForEach(resin.tags, id: \.self) { value in tag(value.text, upgrade: value.isUpgrade) }
            if resin.uncursed {
                uncursedTag
            }
        }
        .padding(.horizontal, compactChips ? 12 : 15)
        .frame(minHeight: compactChips ? 44 : 52)
    }

    func chip(_ chip: BoardChip) -> some View {
        let id = "chip-\(chip.key)"
        let hovered = hoverKey == chip.key
        return Button {
            guard lift == nil, Date.now >= suppressEditingUntil else { return }
            openEditor(RequirementSheet.open(rows: requirements, key: chip.key, resin: query.boardResin,
                                             offerResin: true),
                       key: chip.key, source: id)
        } label: {
            chipContent(chip.face, badges: originBadges(chip), countBeside: memberCountBadge(chip) != nil)
                .glassEffect(.regular.tint(chipTint(chip, hovered: hovered)).interactive(), in: .capsule)
                .glassEffectID(id, in: glass)
                .glassEffectUnion(id: id, namespace: glass)
        }
        .buttonStyle(.plain)
        .matchedTransitionSource(id: id, in: sheetZoom)
        .contentShape(.interaction, Capsule())
        .background(frameReader(id: id))
        .opacity(lift?.id == id ? 0.18 : 1)
        .scaleEffect(reduceMotion ? 1 : (lift?.id == id ? 0.94 : (hovered ? 1.045 : (landedKey == chip.key ? 1.06 : 1))))
        .offset(y: !reduceMotion && hovered ? -3 : 0)
        .animation(boardSpring, value: hovered)
        .simultaneousGesture(liftGesture(id: id))
        .accessibilityLabel(chip.problem.map { "\(chip.description), \($0)" } ?? chip.description)
        .accessibilityActions {
            Button(chip.inCluster ? "Remove alternative" : "Remove requirement", role: .destructive) {
                remove(key: chip.key)
            }
            // The rows the core offers this chip, as the drag would.
            ForEach(chip.join, id: \.self) { target in
                Button("or \(chipName(target))") {
                    join(key: chip.key, target: target)
                }
            }
        }
    }

    func chipName(_ key: Int64) -> String {
        snapshot.chip(key)?.name ?? ""
    }

    func chipTint(_ chip: BoardChip, hovered: Bool) -> Color {
        // A drop the core refuses warns rather than invites.
        if hovered { return lift?.chip?.refusal(onto: chip.key) == nil ? AppTheme.seed.opacity(0.24) : Color.red.opacity(0.22) }
        if landedKey == chip.key { return AppTheme.accent.opacity(0.4) }
        if chip.problem != nil { return Color.red.opacity(0.14) }
        return chip.inCluster ? AppTheme.seed.opacity(0.04) : .white.opacity(0.015)
    }

    /// A face with the stack `badges` given: a chip's own with those its
    /// place shows, or the item a lift carries with none, since it is one
    /// item whatever its stack. A member whose ×N stands `countBeside` it,
    /// as a button, shows only its Σ inline.
    func chipContent(_ face: ChipFace, badges: BoardBadges?, countBeside: Bool = false) -> some View {
        HStack(spacing: compactChips ? 6 : 8) {
            RequirementsChipSprite(face: face, size: compactChips ? 23 : 28)
            Text(face.name)
                .font(compactChips ? .caption.weight(.medium) : .subheadline.weight(.medium))
                .lineLimit(1)
                .minimumScaleFactor(0.85)
                .layoutPriority(-1)
                .foregroundStyle(.primary)
            HStack(spacing: 4) {
                ForEach(face.tags, id: \.self) { value in tag(value.text, upgrade: value.isUpgrade) }
                if face.uncursed {
                    uncursedTag
                }
                if !countBeside, let badge = badges?.count { tag(badge.compactText) }
                if let badge = badges?.total { tag(badge.compactText) }
                RequirementEffectBadge(effect: face.effect, isWildcard: face.item == nil)
                ForEach(face.trailingTags, id: \.self) { value in tag(value.text, upgrade: value.isUpgrade) }
            }
            .fixedSize(horizontal: true, vertical: false)
        }
        .padding(.horizontal, compactChips ? 12 : 15)
        .frame(minHeight: compactChips ? 44 : 52)
    }
}
