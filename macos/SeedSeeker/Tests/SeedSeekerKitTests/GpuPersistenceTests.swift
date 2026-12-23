import Foundation
import XCTest
@testable import SeedSeekerKit

/// GPU acceleration is a preference about this machine, like the worker count:
/// on by default, and never part of anything a query travels in.
@MainActor
final class GpuPersistenceTests: XCTestCase {
    func testUnsetPreferenceIsOnAndNoteIsUnseen() throws {
        let defaults = try scratchDefaults()
        XCTAssertNil(defaults.object(forKey: GpuPersistence.defaultsKey))
        XCTAssertTrue(GpuPersistence.isEnabled(defaults))
        XCTAssertFalse(GpuPersistence.isIntroSeen(defaults))
    }

    func testSavedPreferenceIsReadBack() throws {
        let defaults = try scratchDefaults()
        defaults.set(false, forKey: GpuPersistence.defaultsKey)
        XCTAssertFalse(GpuPersistence.isEnabled(defaults))
        defaults.set(true, forKey: GpuPersistence.defaultsKey)
        XCTAssertTrue(GpuPersistence.isEnabled(defaults))
        // Something that is not a switch position reads as never chosen.
        defaults.set("sometimes", forKey: GpuPersistence.defaultsKey)
        XCTAssertTrue(GpuPersistence.isEnabled(defaults))
    }

    func testNothingAQueryTravelsInCarriesTheSetting() async throws {
        let query = SavedQuery(requirements: [
            try ItemRequirement(key: 1, item: ItemCatalog.findById("wand_frost"), upgrade: 2, kind: .wand),
        ])
        let link = try DeepLink.encodeLink(for: query)
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString).appendingPathComponent("search.json")
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }

        // A checkpoint written by a search the GPU worked on.
        let controller = SearchController(
            engine: GpuScriptEngine([GpuScriptSession([.init(state: .active)])]), checkpointURL: url)
        controller.start(try query.searchRequest())
        try await waitUntil("the GPU is active") { controller.gpuStatus.state == .active }
        controller.interrupt()
        await controller.waitUntilSettled()

        let texts = [
            "query document": String(decoding: try QueryDocument.encode(try query.searchRequest()), as: UTF8.self),
            "saved query": try XCTUnwrap(QueryPersistence.encode(query)),
            "preset": try XCTUnwrap(PresetPersistence.encode([QueryPreset(name: "Sample", query: query)])),
            "results export": ResultsExport.encode(query, seeds: ["AAA-AAA-AAA"], appVersion: "1.0"),
            "copied search": try ResultsExport.queryDocument(for: query),
            // The link is an opaque code, so what it decodes to is checked.
            "shared link": try XCTUnwrap(QueryPersistence.encode(try DeepLink.decode(link))),
            "checkpoint": try String(contentsOf: url, encoding: .utf8),
        ]
        for (name, text) in texts {
            XCTAssertFalse(text.isEmpty, name)
            XCTAssertFalse(text.localizedCaseInsensitiveContains("gpu"), "the \(name) carries a GPU key: \(text)")
        }
    }
}
