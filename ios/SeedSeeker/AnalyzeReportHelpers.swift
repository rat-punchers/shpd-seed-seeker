// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

enum AnalyzeReportHelpers {
    private static let alwaysCategories: Set<String> = ["wand", "ring", "artifact", "trinket"]
    private static let equipmentCategories: Set<String> = ["weapon", "armor"]
    private static let alwaysItems: Set<String> = [
        "potion_of_strength", "potion_of_experience", "scroll_of_upgrade",
        "scroll_of_transmutation", "stone_of_enchantment", "arcane_stylus",
        "stylus", "trinket_catalyst",
    ]
    private static let hiddenCategories: Set<String> = ["gold", "key"]
    private static let questItems: Set<String> = ["ceremonial_candle", "corpse_dust", "embers"]

    static func isListed(_ item: SeedReportDocument.Item) -> Bool {
        !hiddenCategories.contains(item.category) && !questItems.contains(item.id)
    }

    static func isNotable(_ item: SeedReportDocument.Item) -> Bool {
        if item.matched { return true }
        if alwaysCategories.contains(item.category) { return true }
        if equipmentCategories.contains(item.category) {
            let maxUpgrade = max(item.upgrade, item.ranges?.level?.max ?? 0)
            if maxUpgrade >= 1 { return true }
        }
        return alwaysItems.contains(item.id)
    }

    struct FloorGroups {
        var notable: [SeedReportDocument.Item] = []
        var other: [SeedReportDocument.Item] = []
        var shop: [SeedReportDocument.Item] = []
    }

    struct QuestItemGroups {
        var rewards: [SeedReportDocument.Item] = []
        var vaultTreasure: [SeedReportDocument.Item] = []
    }

    static func floorGroups(
        _ floor: SeedReportDocument.Floor,
        quests: [SeedReportDocument.Quest]
    ) -> FloorGroups {
        let floorQuests = quests.filter { $0.depth == floor.depth }
        let hasImp = floorQuests.contains { $0.quest == "imp" }
        var groups = FloorGroups()
        for item in floor.items where isListed(item) {
            if floorQuests.contains(where: { $0.rewards.source == item.source }) { continue }
            if hasImp && item.source == "vault_treasure" { continue }
            if item.source == "shop" { groups.shop.append(item) }
            else if isNotable(item) { groups.notable.append(item) }
            else { groups.other.append(item) }
        }
        return groups
    }

    static func questItems(
        for quest: SeedReportDocument.Quest,
        on floor: SeedReportDocument.Floor
    ) -> QuestItemGroups {
        var groups = QuestItemGroups()
        for item in floor.items where isListed(item) {
            if item.source == quest.rewards.source {
                groups.rewards.append(item)
            } else if quest.quest == "imp" && item.source == "vault_treasure" {
                groups.vaultTreasure.append(item)
            }
        }
        return groups
    }

    static func matchingBranch(
        for quest: SeedReportDocument.Quest,
        on floor: SeedReportDocument.Floor
    ) -> SeedReportDocument.Branch? {
        floor.branches.first { $0.access.quest == quest.quest }
    }

    static func humanize(_ value: String) -> String {
        value.split(separator: "_")
            .map { $0.prefix(1).uppercased() + $0.dropFirst() }
            .joined(separator: " ")
    }

    static func itemDisplayName(_ id: String) -> String {
        ItemCatalog.findById(id)?.name ?? humanize(id)
    }

    static func questTitle(_ quest: String) -> String {
        switch quest {
        case "ghost": "Sad Ghost"
        case "wandmaker": "Old Wandmaker"
        case "blacksmith": "Troll Blacksmith"
        case "imp": "Ambitious Imp"
        default: humanize(quest)
        }
    }

    static func branchLabel(_ kind: String) -> String {
        switch kind {
        case "imp_vault": "Imp Vault"
        case "blacksmith_crystal": "Crystal Mine"
        case "blacksmith_gnoll": "Gnoll Mine"
        default: humanize(kind)
        }
    }

    static func feelingLabel(_ feeling: String?) -> String? {
        FloorFeeling.fromReport(feeling)?.label
    }

    static func alchemyPots(
        for floor: SeedReportDocument.Floor,
        in report: SeedReportDocument
    ) -> [SeedReportDocument.Appearance] {
        guard report.hasSection("alchemyPots") else { return [] }
        return (floor.appearances ?? []).filter { $0.kind == "alchemy_pot" }
    }

    static func alchemyPotDescription(_ pots: [SeedReportDocument.Appearance]) -> String {
        pots.map { pot in
            var parts = ["Alchemy pot"]
            if let room = pot.room { parts.append(humanize(room).lowercased()) }
            if pot.secret { parts.append("in a secret room") }
            return parts.joined(separator: ", ")
        }.joined(separator: "\n")
    }

    /// Deepest floor whose banner has reached or passed the top of the report scroll viewport.
    static func activeFloorDepth(
        bannerTops: [Int: CGFloat],
        threshold: CGFloat = 12
    ) -> Int? {
        bannerTops
            .filter { $0.value <= threshold }
            .map(\.key)
            .max()
    }

    struct MapTarget: Hashable {
        let depth: Int
        let branch: Int
        let name: String?
        var dialogTitle: String { name.map { "\($0) · Floor \(depth)" } ?? "Floor \(depth)" }
        var stepperTitle: String { name ?? "Floor \(depth)" }
    }

    static func heldTrinket(for depth: Int, in report: SeedReportDocument) -> SeedReportDocument.ItemRef? {
        guard report.hasSection("trinketTiming"),
              let trinkets = report.trinkets,
              let timing = trinkets.timing,
              timing.firstEffectiveDepth > 0,
              depth >= timing.firstEffectiveDepth,
              let selected = trinkets.selected,
              selected != "none"
        else { return nil }
        return trinkets.offers.first { $0.id == selected }
    }

    /// Ordered main floors + quest branches so prev/next steps cleanly through mines/vault too.
    static func mapTargets(in report: SeedReportDocument, mapDepths: Set<Int>) -> [MapTarget] {
        var targets: [MapTarget] = []
        for floor in report.floors where mapDepths.contains(floor.depth) {
            targets.append(MapTarget(depth: floor.depth, branch: 0, name: nil))
            if report.hasSection("branches") {
                for branch in floor.branches {
                    targets.append(MapTarget(depth: floor.depth, branch: branch.branch, name: branchLabel(branch.kind)))
                }
            }
        }
        return targets
    }

    static func sourceLabel(_ source: String) -> String {
        switch source {
        case "ground", "heap": "Floor"
        case "chest": "Chest"
        case "crystal_chest": "Crystal chest"
        case "crystal_choice": "Crystal choice"
        case "golden_chest": "Golden chest"
        case "locked_chest": "Locked chest"
        case "locked_room": "Locked room"
        case "tomb": "Tomb"
        case "remains": "Remains"
        case "skeleton": "Skeletal remains"
        case "mimic": "Mimic"
        case "crystal_mimic": "Crystal mimic"
        case "ebony_mimic": "Ebony mimic"
        case "statue": "Animated statue"
        case "sacrificial_fire": "Sacrificial fire"
        case "shop": "Shop"
        case "ghost_reward": "Ghost reward"
        case "wandmaker_reward": "Wandmaker reward"
        case "blacksmith_reward": "Blacksmith reward"
        case "imp_reward": "Imp reward"
        case "vault_treasure": "Imp vault treasure"
        case "well": "Well"
        case "pit": "Chasm room"
        case "crypt": "Crypt"
        case "pedestal": "Pedestal"
        default: humanize(source)
        }
    }

    static func itemLocation(_ item: SeedReportDocument.Item) -> String {
        let base = "Floor \(item.depth), \(sourceLabel(item.source))"
        return item.secret ? "\(base), in a secret room" : base
    }

    struct ItemTitleParts {
        let prefix: String?
        let name: String
        let suffix: String?
        let upgrade: String?
    }

    /// Game title order: `"Shocking assassin's blade +4"`, `"Plate armor of thorns +3"`.
    static func itemTitleParts(_ item: SeedReportDocument.Item) -> ItemTitleParts {
        let level = item.displayedUpgrade
        let upgrade: String? = level > 0 ? "+\(level)" : (level < 0 ? "\(level)" : nil)
        guard let effect = item.effect?.name else {
            return ItemTitleParts(prefix: nil, name: item.name, suffix: nil, upgrade: upgrade)
        }
        if item.category == "armor" {
            return ItemTitleParts(
                prefix: nil, name: item.name, suffix: " of \(effect.lowercased())", upgrade: upgrade
            )
        }
        let lowerName = item.name.prefix(1).lowercased() + item.name.dropFirst()
        return ItemTitleParts(prefix: "\(effect) ", name: lowerName, suffix: nil, upgrade: upgrade)
    }

    static func upgradeTierColor(_ level: Int) -> Color {
        switch level {
        case ..<0: AppTheme.curse
        case 1: AppTheme.upgrade
        case 2: Color(red: 96/255, green: 178/255, blue: 255/255)
        case 3: Color(red: 192/255, green: 132/255, blue: 252/255)
        default: AppTheme.seed
        }
    }

    static func effectBorderColor(_ item: SeedReportDocument.Item) -> Color? {
        if let effect = item.effect {
            if effect.kind == "curse" { return AppTheme.curse }
            if let glow = effectGlow(effect.name) { return AppTheme.glowDisplayColor(glow) }
        }
        return item.cursed ? AppTheme.curse : nil
    }
}

extension FloorFeeling {
    /// Report JSON uses the game's snake-case feeling name.
    static func fromReport(_ name: String?) -> FloorFeeling? {
        switch name {
        case nil, "none": nil
        case "chasm": .chasm
        case "water": .water
        case "grass": .grass
        case "dark": .dark
        case "large": .large
        case "traps": .traps
        case "secrets": .secrets
        default: nil
        }
    }
}
