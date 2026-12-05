// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit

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
        if equipmentCategories.contains(item.category) && item.upgrade >= 1 { return true }
        return alwaysItems.contains(item.id)
    }

    struct FloorGroups {
        var notable: [SeedReportDocument.Item] = []
        var other: [SeedReportDocument.Item] = []
        var shop: [SeedReportDocument.Item] = []
    }

    static func floorGroups(
        _ floor: SeedReportDocument.Floor,
        quests: [SeedReportDocument.Quest]
    ) -> FloorGroups {
        let floorQuests = quests.filter { $0.depth == floor.depth }
        var groups = FloorGroups()
        for item in floor.items where isListed(item) {
            if floorQuests.contains(where: { $0.rewards.source == item.source }) { continue }
            if item.source == "shop" { groups.shop.append(item) }
            else if isNotable(item) { groups.notable.append(item) }
            else { groups.other.append(item) }
        }
        return groups
    }

    static func questTitle(_ quest: String) -> String {
        switch quest {
        case "ghost": "Sad Ghost"
        case "wandmaker": "Old Wandmaker"
        case "blacksmith": "Blacksmith"
        case "imp": "Ambitious Imp"
        default: quest.replacingOccurrences(of: "_", with: " ").capitalized
        }
    }

    static func branchLabel(_ kind: String) -> String {
        switch kind {
        case "imp_vault": "Imp Vault"
        case "blacksmith_crystal", "blacksmith_gnoll": "Blacksmith Mine"
        default: kind.replacingOccurrences(of: "_", with: " ").capitalized
        }
    }

    static func feelingLabel(_ feeling: String?) -> String? {
        FloorFeeling.fromReport(feeling)?.label
    }
}

extension FloorFeeling {
    /// Report JSON uses the game's snake-case feeling name.
    static func fromReport(_ name: String?) -> FloorFeeling? {
        switch name {
        case nil, "none": .none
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
