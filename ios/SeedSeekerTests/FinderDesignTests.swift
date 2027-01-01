// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI
import UIKit
import XCTest
@testable import SeedSeeker

@MainActor
final class FinderDesignTests: XCTestCase {
    func testDepthShortcutsAndMenuFollowEngineOptions() throws {
        XCTAssertEqual(FinderDepth.stops, [4, 9, 14, 19, 24])
        let menu = FinderDepth.stops.flatMap { FinderDepth.options(in: AnalyzeArt.regionIndex(for: $0)) }
        XCTAssertEqual(menu, FloorLimits.options)
        XCTAssertTrue(menu.contains(20))
        XCTAssertNotNil(UIImage(named: "Moonkeep"))
        XCTAssertNotNil(UIImage(named: "Stargate"))
        for depth in FinderDepth.stops {
            XCTAssertNotNil(UIImage(named: "Depth\(AnalyzeArt.regionIndex(for: depth))"))
        }
    }

    func testCatalogLookupCanChangeFamiliesWithoutEditingOriginalDraft() throws {
        let original = try XCTUnwrap(RequirementSheet.open(rows: [], offerResin: true))
        let index = RequirementCatalogIndex(sheet: original)
        XCTAssertTrue(index.matches("never an item").isEmpty)
        let resinHit = try XCTUnwrap(index.matches("resin").first)
        XCTAssertTrue(resinHit.items.contains(where: \.isArcaneResin))
        let resin = try XCTUnwrap(resinHit.source.changing(.item(RequirementSheet.arcaneResin)))
        XCTAssertTrue(resin.form.resinPicked)
        for (text, id) in [("  Wealth  RING", "ring_wealth"), ("wand fire", "wand_fireblast")] {
            let matches = index.matches(text)
            let hit = try XCTUnwrap(matches.first { $0.items.contains { $0.id == id } })
            let picked = try XCTUnwrap(hit.source.changing(.item(id)))
            XCTAssertEqual(picked.form.item.value, id)
            guard case .saved(let result) = picked.save(onto: []) else {
                return XCTFail("Could not save \(id)")
            }
            XCTAssertEqual(result.rows.first?.item?.id, id)
        }
        XCTAssertEqual(original.form.item.value, index.families.first {
            $0.form.category.value == original.form.category.value
        }?.form.item.value)
    }

    func testSummaryTracksResultQueryAcrossDraftChanges() throws {
        let key = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: key))
        let checkpoint = URL.temporaryDirectory.appendingPathComponent(key)
        defer {
            defaults.removePersistentDomain(forName: key)
            try? FileManager.default.removeItem(at: checkpoint)
        }
        let model = AppModel(defaults: defaults, checkpointURL: checkpoint)
        XCTAssertTrue(model.canSearch)
        let original = model.query
        model.controller.loadImported(seeds: ["AAA-AAA-AAA"], query: original)
        model.showResults = true
        model.query = BuiltInPresets.necromancer.query.loadedForBoard()
        XCTAssertFalse(model.showResults)
        let previous = try XCTUnwrap(model.controller.exportQuery)
        XCTAssertEqual(FinderResults.summary(of: previous), FinderResults.summary(of: original))
        XCTAssertNotEqual(FinderResults.summary(of: previous), FinderResults.summary(of: model.query))
        XCTAssertEqual(model.controller.results.first?.seed, "AAA-AAA-AAA")
    }

    func testFinderAndLaunchLayoutsAtPhoneTabletAndAccessibilitySizes() throws {
        let key = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: key))
        let checkpoint = URL.temporaryDirectory.appendingPathComponent(key)
        defer {
            defaults.removePersistentDomain(forName: key)
            try? FileManager.default.removeItem(at: checkpoint)
        }
        let model = AppModel(defaults: defaults, checkpointURL: checkpoint)
        for (width, size) in [(375.0, DynamicTypeSize.large), (1024.0, .large), (375.0, .accessibility2)] {
            let views = [
                AnyView(SeedSeekerRootView(model: model)),
                AnyView(AnalyzeWorkspace(model: model.analyze)),
                AnyView(FinderDepthPicker(limit: .constant(20))),
                AnyView(PresetsView(query: .constant(model.query), presets: .constant([])))
            ]
            for view in views {
                let host = UIHostingController(rootView: view.environment(\.dynamicTypeSize, size))
                host.view.frame = CGRect(x: 0, y: 0, width: width, height: 812)
                host.view.setNeedsLayout()
                host.view.layoutIfNeeded()
                let fit = host.sizeThatFits(in: host.view.bounds.size)
                XCTAssertGreaterThan(fit.height, 0)
                XCTAssertLessThanOrEqual(fit.width, width + 1)
            }
        }
    }
}
