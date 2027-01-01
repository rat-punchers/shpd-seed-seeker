// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import Foundation

struct ScoutBrowserState: Equatable {
    var filter = ""
    var matchesOnly = false
    var selection: ScoutInventory.ID?
    var detail: ScoutInventory.ID?
    var filtering: Bool { matchesOnly || !filter.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    mutating func resetSelection() {
        selection = nil
        detail = nil
    }

    mutating func choose(_ id: ScoutInventory.ID) {
        selection = id
        detail = detail == id ? nil : id
    }
}

/// Engine indices are stable within one report. Two identical drops can have
/// the same ScoutItem.id but only one may be part of a matching assignment.
struct ScoutInventory {
    enum ID: Hashable { case drop(Int), artifact(Int), trinket(Int) }

    struct Row: Identifiable {
        let id: ID
        let item: CatalogItem
        let drop: ScoutItem?
        let location: String
        let matched: Bool
        var donor = false
        var excluded = false
        var alternate = false
        var foundNaturally = false
        var offer: Int?
        var applied = false

        var typeName: String {
            switch item.kind {
            case .weapon, .meleeWeapon, .thrownWeapon: "Weapon"
            case .armor: "Armor"
            case .ring: "Ring"
            case .wand: "Wand"
            case .artifact: "Artifact"
            case .trinket: "Trinket"
            }
        }

        var upgrade: String? {
            if applied { return "+3" }
            guard let level = drop?.displayedUpgrade, level != 0 else { return nil }
            return level > 0 ? "+\(level)" : String(level)
        }

        var choice: String? {
            switch drop?.accessibility {
            case .choice(let group, let option): return "Choice \(ScoutChoiceStatus.letter(group)) · Option \(option + 1)"
            case .scenarios(let group, _): return "Scenario \(ScoutChoiceStatus.letter(group))"
            default: return nil
            }
        }

        var qualifiers: [String] {
            var values = [String]()
            if let effect = drop?.effect { values.append(effect) }
            if drop?.cursed == true { values.append("Cursed") }
            if drop?.secret == true { values.append("Secret") }
            if let offer { values.append("Catalyst option \(offer)") }
            if let choice, offer == nil { values.append(choice) }
            if excluded { values.append("Excluded by search") }
            else if alternate { values.append("Alternative to match") }
            if donor { values.append("Arcane Resin donor") }
            if foundNaturally { values.append("Also found in dungeon") }
            return values
        }

        var summary: String {
            ([item.name, upgrade, item.tier.map { "Tier \($0)" }, drop.map { "Floor \($0.depth)" },
              location, matched ? "Match" : nil].compactMap { $0 } + qualifiers).joined(separator: ", ")
        }
    }

    struct Floor: Identifiable {
        let id: Int
        let title: String
        let subtitle: String
        let quest: ScoutQuest?
        let mapAvailable: Bool
        var rows: [Row]
        var isDeck: Bool { id == ScoutInventory.artifactDeck || id == ScoutInventory.trinketDeck }
        var hasMatches: Bool { rows.contains(where: \.matched) }
    }

    struct Results {
        let floors: [Floor]
        let targets: [ID]

        /// With no text filter, Find Next jumps directly between engine matches.
        func next(after id: ID?, backwards: Bool) -> ID? {
            guard !targets.isEmpty else { return nil }
            guard let id, let index = targets.firstIndex(of: id) else { return backwards ? targets.last : targets.first }
            return targets[(index + (backwards ? -1 : 1) + targets.count) % targets.count]
        }
    }

    static let artifactDeck = Int.max - 1
    static let trinketDeck = Int.max
    let floors: [Floor]
    let maps: [Int]
    private var index: [ID: String] = [:]

    init(world: ScoutWorld, marks: ScoutMatches?, levels: [Int]) {
        let matched = marks?.matched ?? []
        let choices = ScoutChoiceStatus(items: world.items, matched: matched, excluded: marks?.excluded ?? [])
        let grouped = Dictionary(grouping: world.items.enumerated(), by: { $0.element.depth })
        let known = Set(grouped.keys).union(world.feelings.keys).union(world.quests.map(\.depth))
        let limit = known.max() ?? 0
        maps = levels.filter { $0 <= limit }.sorted()
        let available = Set(maps)
        var sections: [Floor] = []
        for depth in known.union(available).sorted() {
            let quest = world.quests.first { $0.depth == depth }
            var label = [Region.at(depth).rawValue]
            if let feeling = world.feelings[depth], feeling != .none {
                label.append(feeling.label.replacingOccurrences(of: " floor", with: ""))
            }
            if world.isFarmingFloor(depth) { label.append("Garden") }
            let rows: [Row] = (grouped[depth] ?? []).map { offset, item in
                let selected = matched.contains(offset)
                let excluded = marks?.excluded.contains(offset) == true
                let offer = world.trinketOrder.prefix(4).firstIndex { $0.id == item.item.id }
                return Row(id: .drop(offset), item: item.item, drop: item, location: item.source.label,
                           matched: selected, donor: marks?.resinDonors.contains(offset) == true, excluded: excluded,
                           alternate: choices.isDimmed(item.accessibility, matched: selected),
                           offer: offer.map { $0 + 1 }, applied: item.item.id == world.selectedTrinket)
            }
            sections.append(Floor(id: depth, title: "Floor \(depth)", subtitle: label.joined(separator: " · "),
                                  quest: quest, mapAvailable: available.contains(depth), rows: rows))
        }
        let artifacts = world.startingArtifactDeck(matches: marks).enumerated().map { i, entry in
            Row(id: .artifact(i), item: entry.item, drop: nil, location: "Artifact \(i + 1)", matched: entry.matched,
                foundNaturally: entry.availableInDungeon)
        }
        let trinkets = world.trinketOrder.dropFirst(4).enumerated().map { i, item in
            Row(id: .trinket(i), item: item, drop: nil, location: "Trinket \(i + 1)",
                matched: marks?.transmutedTrinkets.contains(i) == true)
        }
        for (id, name, rows) in [(Self.artifactDeck, "Artifacts", artifacts), (Self.trinketDeck, "Trinkets", trinkets)]
            where !rows.isEmpty {
            sections.append(Floor(id: id, title: name, subtitle: "Transmutation order", quest: nil,
                                  mapAvailable: false, rows: rows))
        }
        floors = sections
        for section in sections {
            let meta = Self.metadata(section)
            for row in section.rows {
                let kind = row.offer == nil ? row.typeName : "Magical Catalyst " + row.typeName
                index[row.id] = Self.normalize([row.summary, kind, meta, row.choice ?? ""].joined(separator: " "))
            }
        }
    }

    private static func metadata(_ floor: Floor) -> String {
        var parts = [floor.title, floor.subtitle]
        if let quest = floor.quest { parts += [quest.kind.giverLabel, quest.variant.label] }
        return parts.joined(separator: " ")
    }

    private static func normalize(_ value: String) -> String {
        value.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: .current)
    }

    func results(_ state: ScoutBrowserState) -> Results {
        let words = Self.normalize(state.filter).split(whereSeparator: \.isWhitespace).map(String.init)
        var depths = Set<Int>()
        var terms: [String] = []
        for word in words {
            if terms.last == "tier", Int(word) != nil {
                terms[terms.count - 1] += " " + word
                continue
            }
            let number = word.hasPrefix("f") ? String(word.dropFirst()) : word
            if let depth = Int(number), !word.hasPrefix("+") { depths.insert(depth) }
            else { terms.append(word) }
        }
        // An exact family name denotes loot. "wand" should not select
        // every unrelated drop on the Wandmaker’s floor.
        let families: Set<String> = ["weapon", "armor", "wand", "ring", "artifact", "trinket"]
        let family = terms.first(where: families.contains)
        let filtered = floors.compactMap { floor -> Floor? in
            guard depths.isEmpty || (!floor.isDeck && depths.contains(floor.id)) else { return nil }
            var result = floor
            result.rows = floor.rows.filter { row in
                guard !state.matchesOnly || row.matched else { return false }
                if let family, family != row.typeName.lowercased() { return false }
                return terms.allSatisfy { term in index[row.id]?.contains(term) == true }
            }
            if result.rows.isEmpty {
                let meta = Self.normalize(Self.metadata(floor))
                guard family == nil, !state.matchesOnly, terms.allSatisfy({ meta.contains($0) }) else { return nil }
            }
            return result
        }
        let targets = filtered.flatMap(\.rows).filter { !words.isEmpty || $0.matched }.map(\.id)
        return Results(floors: filtered, targets: targets)
    }
}
