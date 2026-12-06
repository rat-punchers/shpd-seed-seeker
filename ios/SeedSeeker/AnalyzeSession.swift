// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import Observation
import SeedSeekerKit

/// One Scout Analyze session: request context plus the loaded report.
@MainActor @Observable
final class AnalyzeSession: Identifiable {
    let id = UUID()
    var seedInput: String
    var challenges: [String]
    var lorePages: Bool
    var trinket: String?
    var queryJSON: Data?
    let isResultsTab: Bool
    private(set) var report: SeedReportDocument?
    private(set) var error: String?
    private(set) var regenError: String?
    private(set) var cancelled = false
    private(set) var loading = false
    private var generation = 0
    private var activeTask: Task<Void, Never>?

    init(
        seed: String,
        challenges: [String] = [],
        lorePages: Bool = false,
        trinket: String? = nil,
        queryJSON: Data? = nil,
        isResultsTab: Bool = false
    ) {
        seedInput = SeedCode.formatInput(seed)
        self.challenges = Array(Set(challenges)).sorted()
        self.lorePages = lorePages
        self.trinket = trinket
        self.queryJSON = queryJSON
        self.isResultsTab = isResultsTab
    }

    var title: String {
        if isResultsTab { return "Results" }
        return report?.seed.code ?? seedInput
    }

    var displaySeedCode: String { report?.seed.code ?? seedInput }

    var ringGems: RingGems? {
        report?.ringGems.flatMap(RingGems.init(ordinals:))
    }

    var challengeMask: Int {
        EngineInfo.shared.challengeNames
            .filter { challenges.contains($0.value) }
            .reduce(0) { $0 | $1.key }
    }

    var seedLink: AnalyzeSeedLink {
        AnalyzeSeedLink(seed: displaySeedCode, challenges: challenges, lorePages: lorePages, trinket: trinket)
    }

    var mapWorld: ScoutWorld? {
        guard let report else { return nil }
        let offers = report.trinkets?.offers.compactMap { ItemCatalog.findById($0.id) } ?? []
        let feelings = Dictionary(uniqueKeysWithValues: report.floors.compactMap { floor -> (Int, FloorFeeling)? in
            guard let feeling = FloorFeeling.fromReport(floor.feeling) else { return nil }
            return (floor.depth, feeling)
        })
        let floorRooms = Dictionary(uniqueKeysWithValues: report.floors.compactMap { floor -> (Int, Set<String>)? in
            guard let rooms = floor.rooms, !rooms.isEmpty else { return nil }
            return (floor.depth, Set(rooms))
        })
        let quests = (report.quests ?? []).compactMap(Self.scoutQuest)
        let items = report.floors.flatMap { floor in
            floor.items.compactMap { item -> ScoutItem? in
                guard let catalog = ItemCatalog.findById(item.id) else { return nil }
                return ScoutItem(
                    item: catalog,
                    depth: item.depth,
                    upgrade: item.upgrade,
                    effect: item.effect?.name,
                    cursed: item.cursed,
                    source: Self.scoutItemSource(item.source),
                    secret: item.secret
                )
            }
        }
        return ScoutWorld(
            seed: report.seed.code,
            quests: quests,
            items: items,
            ringGems: ringGems ?? .catalogDefault,
            trinketOrder: offers,
            feelings: feelings,
            selectedTrinket: report.trinkets?.selected,
            floorRooms: floorRooms
        )
    }

    func persistedContext() -> PersistedAnalyzeSession {
        PersistedAnalyzeSession(
            seed: displaySeedCode,
            challenges: challenges,
            lorePages: lorePages,
            trinket: trinket,
            isResultsTab: isResultsTab
        )
    }

    func hasSameContext(challenges: [String], lorePages: Bool, trinket: String?, queryJSON: Data?) -> Bool {
        self.challenges == Array(Set(challenges)).sorted()
            && self.lorePages == lorePages
            && self.trinket == trinket
            && self.queryJSON == queryJSON
    }

    func replace(
        seed: String,
        challenges: [String],
        lorePages: Bool = false,
        trinket: String?,
        queryJSON: Data?,
        onComplete: (() -> Void)? = nil
    ) {
        let formatted = SeedCode.formatInput(seed)
        let seedChanged = formatted != seedInput && formatted != report?.seed.code
        seedInput = formatted
        self.challenges = Array(Set(challenges)).sorted()
        self.lorePages = lorePages
        self.trinket = trinket
        self.queryJSON = queryJSON
        if seedChanged { report = nil }
        load(onComplete: onComplete)
    }

    func cancel() {
        activeTask?.cancel()
        activeTask = nil
        generation += 1
        loading = false
        if report == nil { cancelled = true }
    }

    func load(onComplete: (() -> Void)? = nil) {
        let seed = SeedCode.formatInput(seedInput)
        guard SeedCode.isScoutable(seed) else {
            error = "Choose a daily date or enter a XXX-XXX-XXX seed"
            return
        }
        seedInput = seed
        runLoad(
            seed: seed,
            challenges: challenges,
            lorePages: lorePages,
            trinket: trinket,
            atomicSettings: false,
            onComplete: onComplete
        )
    }

    func selectTrinket(_ id: String?, onComplete: (() -> Void)? = nil) {
        trinket = id ?? "none"
        regenError = nil
        load(onComplete: onComplete)
    }

    /// Commits run-setting changes atomically on success so a failure keeps the
    /// visible report and surfaces an inline regeneration error.
    func updateRunSettings(
        challenges nextChallenges: [String],
        lorePages nextLore: Bool,
        onComplete: (() -> Void)? = nil
    ) {
        let normalized = Array(Set(nextChallenges)).sorted()
        if report == nil {
            challenges = normalized
            lorePages = nextLore
            load(onComplete: onComplete)
            return
        }
        runLoad(
            seed: displaySeedCode,
            challenges: normalized,
            lorePages: nextLore,
            trinket: trinket,
            atomicSettings: true,
            onComplete: onComplete
        )
    }

    private func runLoad(
        seed: String,
        challenges nextChallenges: [String],
        lorePages nextLore: Bool,
        trinket nextTrinket: String?,
        atomicSettings: Bool,
        onComplete: (() -> Void)?
    ) {
        activeTask?.cancel()
        loading = true
        cancelled = false
        if atomicSettings { regenError = nil } else { error = nil; regenError = nil }
        generation += 1
        let current = generation
        let request = SeedReportRequest(
            seed: seed,
            challenges: nextChallenges,
            lorePages: nextLore,
            trinket: nextTrinket,
            queryJSON: queryJSON
        )
        activeTask = Task {
            do {
                let document = try await SeedReportClient.shared.load(request)
                guard !Task.isCancelled, generation == current else { return }
                challenges = nextChallenges
                lorePages = nextLore
                report = document
                error = nil
                regenError = nil
                if let selected = document.trinkets?.selected {
                    trinket = selected
                } else if trinket == nil {
                    trinket = "none"
                }
                onComplete?()
            } catch {
                guard !Task.isCancelled, generation == current else { return }
                let message = Self.describe(error)
                if atomicSettings && report != nil {
                    regenError = message
                } else {
                    self.error = message
                }
            }
            if generation == current { loading = false }
        }
    }

    private static func scoutQuest(_ quest: SeedReportDocument.Quest) -> ScoutQuest? {
        let variant: ScoutQuestVariant? = switch (quest.quest, quest.variant) {
        case ("ghost", "fetid_rat"): .fetidRat
        case ("ghost", "gnoll_trickster"): .gnollTrickster
        case ("ghost", "great_crab"): .greatCrab
        case ("wandmaker", "corpse_dust"): .corpseDust
        case ("wandmaker", "elemental_embers"): .elementalEmbers
        case ("wandmaker", "rotberry"): .rotberry
        case ("blacksmith", "crystal"): .crystal
        case ("blacksmith", "gnoll"): .gnoll
        case ("imp", _): .vault
        default: nil
        }
        return variant.map { ScoutQuest(variant: $0, depth: quest.depth) }
    }

    private static func scoutItemSource(_ raw: String) -> ScoutItemSource {
        switch raw {
        case "chest": .chest
        case "locked_chest": .lockedChest
        case "crystal_chest", "crystal_choice": .crystalChest
        case "tomb": .tomb
        case "skeleton": .skeleton
        case "sacrificial_fire": .sacrificialFire
        case "mimic": .mimic
        case "golden_mimic": .goldenMimic
        case "crystal_mimic": .crystalMimic
        case "statue": .statue
        case "armored_statue": .armoredStatue
        case "shop": .shop
        case "ghost_reward": .ghostReward
        case "wandmaker_reward": .wandmakerReward
        case "blacksmith_reward": .blacksmithReward
        case "imp_reward": .impReward
        case "vault_treasure": .vaultTreasure
        default: .heap
        }
    }

    private static func describe(_ error: Error) -> String {
        if let localized = error as? LocalizedError, let text = localized.errorDescription {
            return text
        }
        if error is DecodingError { return "The seed report response could not be read." }
        return "The seed report could not be generated."
    }
}
