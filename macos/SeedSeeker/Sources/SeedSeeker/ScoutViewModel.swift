import SeedSeekerKit
import SwiftUI

// MARK: - Scout / seed detail

@MainActor @Observable final class ScoutViewModel {
    var input = ""
    var browser = ScoutBrowserState()
    private(set) var inventory: ScoutInventory?
    private(set) var world: ScoutWorld?
    var error: String?
    private(set) var loading = false
    private(set) var openMapDepth: Int?

    /// Keep a disclosed map when visiting the preset library or switching
    /// trinkets. A different run always starts with the maps closed.
    func toggleMap(_ depth: Int) {
        guard world != nil, EngineInfo.shared.levelMapDepths.contains(depth) else { return }
        openMapDepth = openMapDepth == depth ? nil : depth
    }

    /// Anchor for result navigation: the seed of the most recent scout
    /// request, set synchronously so rapid steps chain even while a scout is
    /// in flight. A failed request falls back to the rendered manifest's seed.
    private(set) var requestedSeed: String?
    private var generation = 0
    private(set) var renderedRequest: Data?
    private(set) var renderedQuery: SearchRequest?
    private(set) var renderedChallenges = 0
    private(set) var matches: ScoutMatches?
    private let engine = ProductionSeedFinderEngine()
    func scout(_ seed: String? = nil, challenges: Int, query: SearchRequest?, trinket: String? = nil) {
        if let seed { input = SeedCode.formatInput(seed) }
        guard SeedCode.isScoutable(input) else { error = "Choose a daily date or enter a XXX-XXX-XXX seed"; return }
        let requested = input; requestedSeed = requested; loading = true; error = nil
        // Only the latest request may publish: unsequenced completions would
        // let an older manifest land under a newer position indicator.
        generation += 1
        let current = generation
        Task {
            do {
                let request = try ScoutCodec.encodeRequest(seed: requested, challenges: challenges, query: query, trinket: trinket)
                let scouted = try await engine.scoutSeed(requested, challenges: challenges, query: query, trinket: trinket)
                let marked: ScoutMatches?
                if let query {
                    marked = try? await Task.detached { try ScoutMatches.mark(request, query: QueryDocument.encode(query)) }.value
                } else { marked = nil }
                guard current == generation else { return }
                if scouted.seed != world?.seed || renderedChallenges != challenges { openMapDepth = nil }
                browser.resetSelection()
                if (marked?.totalRequirements ?? 0) == 0 { browser.matchesOnly = false }
                inventory = ScoutInventory(world: scouted, marks: marked, levels: EngineInfo.shared.levelMapDepths.sorted())
                world = scouted
                renderedRequest = request
                renderedQuery = query
                renderedChallenges = challenges
                matches = marked
            } catch {
                guard current == generation else { return }
                self.error = error.localizedDescription
                requestedSeed = world?.seed
            }
            loading = false
        }
    }
}

/// Position of the scouted seed within the ordered search results.
struct ResultPosition {
    let index: Int
    let total: Int
}
