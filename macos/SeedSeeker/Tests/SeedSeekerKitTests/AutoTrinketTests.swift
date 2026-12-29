import Foundation
import XCTest
@testable import SeedSeekerKit

final class AutoTrinketTests: XCTestCase {
    private func query() throws -> SavedQuery {
        try ResultsExport.decodeQuery(["max_depth": 19, "auto_apply_trinket": true,
            "requirements": [["kind": "weapon", "effect": "Grim"]]])
    }

    func testDefaultsAndExplicitNoneSurviveDocuments() throws {
        let saved = try query()
        XCTAssertTrue(SavedQuery(requirements: []).autoApplyTrinket)
        XCTAssertFalse(try ResultsExport.decodeQuery(["requirements": [["item": "runic_blade"]]]).autoApplyTrinket)
        XCTAssertTrue(try DeepLink.decode(DeepLink.encodeLink(for: saved)).autoApplyTrinket)
        let restored = try ResultsExport.decode(ResultsExport.encode(saved,
            seeds: ["SRU-YSU-QHS", "EYY-RUL-LQG"], appVersion: "test", trinkets: ["parchment_scrap", nil]))
        XCTAssertEqual(restored.trinkets, ["parchment_scrap", nil])
        XCTAssertTrue(restored.query.autoApplyTrinket)
    }

    func testNativeRefineStripsAndRestoresNeededTrinkets() async throws {
        let saved = try query(); let query = try saved.searchRequest()
        let engine = ProductionSeedFinderEngine()
        let matches = try await engine.filterRecipes(query, base: query, recipes: [
            SeedResult(seed: "SRU-YSU-QHS", matchedRequirements: 1, selectedTrinket: "parchment_scrap"),
            SeedResult(seed: "EYY-RUL-LQG", matchedRequirements: 1, selectedTrinket: "parchment_scrap"),
        ])
        XCTAssertEqual(matches.map(\.selectedTrinket), ["parchment_scrap", nil])
        let whip = try ItemRequirement(key: 2, item: XCTUnwrap(ItemCatalog.findById("whip")), upgrade: 0, effect: .oneOf(["Venomous"]), kind: .weapon, upgradeMatch: .any)
        let refined = try SearchRequest(requirements: query.requirements + [whip], maximumDepth: 19, autoApplyTrinket: true)
        let restored = try await engine.filterRecipes(refined, base: query, recipes: [matches[1]])
        XCTAssertEqual(restored.map(\.selectedTrinket), ["parchment_scrap"])
    }

    func testRequiredStartingTrinketRetainsABeneficialAutomaticRecipe() async throws {
        let engine = ProductionSeedFinderEngine()
        let base = try query().searchRequest()
        let recipes = [SeedResult(seed: "SRU-YSU-QHS", matchedRequirements: 1, selectedTrinket: "parchment_scrap")]
        for selected in [false, true] {
            let saved = try ResultsExport.decodeQuery(["max_depth": 19, "auto_apply_trinket": true,
                "requirements": [["kind": "weapon", "effect": "Grim"],
                                 ["item": "parchment_scrap", "select_trinket": selected]]])
            let matches = try await engine.filterRecipes(saved.searchRequest(), base: base, recipes: recipes)
            XCTAssertEqual(matches.map(\.selectedTrinket), ["parchment_scrap"])
        }
        let disabled = try SearchRequest(requirements: base.requirements, maximumDepth: 19, autoApplyTrinket: false)
        let matches = try await engine.filterRecipes(disabled, base: base, recipes: recipes)
        XCTAssertTrue(matches.isEmpty)
    }
}

/// Script traversal delivery and cancellation. Verification always uses
/// the production engine, including reconstruction from the source query.
private actor RecipeEngine: SeedFinderEngine {
    let hit: SeedResult
    private(set) var resumes: [Int64] = []
    private(set) var verifications: [(base: Data, recipes: [SeedResult])] = []
    init(hit: SeedResult) { self.hit = hit }

    func startSearch(_ request: SearchRequest, workers: Int) async throws -> any SeedFinderSearchSession {
        GpuScriptSession([.off], result: hit)
    }
    func startResumedSearch(_ request: SearchRequest, resumeFrom: Int64, scanLen: Int64,
                            workers: Int) async throws -> any SeedFinderSearchSession {
        resumes.append(resumeFrom)
        return GpuScriptSession([.off])
    }
    func filterRecipes(_ request: SearchRequest, base: SearchRequest, recipes: [SeedResult]) async throws -> [SeedResult] {
        verifications.append((try QueryDocument.encode(base), recipes))
        return try await ProductionSeedFinderEngine().filterRecipes(request, base: base, recipes: recipes)
    }
    func filterSeeds(_ request: SearchRequest, seeds: [String]) async throws -> [String] {
        throw SeedFinderEngineError.invalidArgument
    }
    func scoutSeed(_ seed: String, challenges: Int) async throws -> ScoutWorld {
        throw SeedFinderEngineError.invalidArgument
    }
}

extension AutoTrinketTests {
    @MainActor
    func testCancelledRediscoveryKeepsItsRecipeOnlyForTheSameTraversal() async throws {
        let ring = try ResultsExport.decodeQuery(["max_depth": 19, "requirements": [["kind": "ring"]]])
        let grim = try query().searchRequest()
        let seed = try XCTUnwrap(SeedCode.parse("SRU-YSU-QHS"))
        let scan = try await ProductionSeedFinderEngine().startResumedSearch(
            grim, resumeFrom: seed.value, scanLen: 1, workers: 1)
        var result: SeedResult?
        try await waitUntil("the known one-seed Grim match") {
            result = try? await scan.poll(1).first
            return result != nil
        }
        await scan.close()
        let hit = try XCTUnwrap(result)
        XCTAssertEqual(hit.selectedTrinket, "parchment_scrap")
        let engine = RecipeEngine(hit: hit)
        let url = URL.temporaryDirectory.appendingPathComponent(UUID().uuidString).appendingPathComponent("search.json")
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let finder = SearchController(engine: engine, checkpointURL: url)
        finder.loadImported(seeds: [seed.code], query: ring)
        finder.start(grim)
        try await waitUntil("the scan rediscovers the rejected ring seed") { finder.scannedSeeds > 0 }
        XCTAssertEqual(finder.refinedKept, 0)
        XCTAssertEqual(finder.results, [hit])
        finder.cancel()
        await finder.waitUntilSettled()
        XCTAssertEqual(finder.state, .cancelled)

        let restored = SearchController(engine: engine, checkpointURL: url)
        restored.start(grim)
        try await waitUntil("the resumed remainder") { restored.scannedSeeds > 0 }
        restored.cancel()
        await restored.waitUntilSettled()
        let resumes = await engine.resumes
        XCTAssertEqual(resumes, [3])
        XCTAssertEqual(restored.refinedKept, 1)
        XCTAssertEqual(restored.results, [hit])
        let original = try ring.searchRequest()
        restored.start(original)
        try await waitUntil("the original query checks the retained pool") { restored.scannedSeeds > 0 }
        restored.cancel()
        await restored.waitUntilSettled()
        let filters = await engine.verifications
        XCTAssertEqual(filters.map(\.base), try [original, grim, original].map(QueryDocument.encode))
        XCTAssertEqual(filters.flatMap(\.recipes).map(\.selectedTrinket), [nil, "parchment_scrap", nil])
        XCTAssertEqual(restored.results.map(\.selectedTrinket), [nil], "a duplicate scan hit cannot replace a survivor")
    }
}
