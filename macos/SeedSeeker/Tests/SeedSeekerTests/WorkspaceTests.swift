// SPDX-License-Identifier: GPL-3.0-or-later
import AppKit
import SeedSeekerKit
import SwiftUI
import XCTest
@testable import SeedSeeker

@MainActor
final class WorkspaceTests: XCTestCase {
    func testBuilderCategoriesMatchEditorAndArtwork() throws {
        let blank = try XCTUnwrap(RequirementSheet.open(rows: [], offerResin: true))
        XCTAssertEqual(Set(blank.form.category.options.compactMap(\.value)), Set(ItemCategory.allCases.map(\.rawValue)))
        for category in ItemCategory.allCases {
            let changed = try XCTUnwrap(blank.changing(.category(category.rawValue)))
            XCTAssertEqual(changed.form.category.value, category.rawValue)
            let item = try XCTUnwrap(category.item)
            XCTAssertTrue(changed.form.item.options.contains { $0.value == item.id })
        }
    }

    func testSeedEntryAndFloorIndexUseEngineConventions() {
        for _ in 0..<8 { XCTAssertTrue(SeedCode.isCanonical(SeedEntry.randomCode())) }
        XCTAssertEqual([1, 6, 11, 16, 21].map(Region.at), Region.allCases)
        XCTAssertEqual([5, 10, 15, 20, 24].map(Region.at), Region.allCases)
    }

    func testRestoringPresetKeepsFarmingFloorsAndUsesGlobalChallenges() throws {
        var saved = BuiltInPresets.ringOfWealth.query
        let json = try XCTUnwrap(QueryPersistence.encode(saved))
        saved.challenges = Challenge.darkness.rawValue
        let restored = ContentView.restoredQuery(json, challenges: saved.challenges)
        XCTAssertEqual(restored, saved.loadedForBoard())
        XCTAssertEqual(restored.floorRequirements.map(\.depth), [17])
    }

    func testPinsChangeNavigationWithoutChangingExportOrder() throws {
        let codes = ["AAA-AAA-AAA", "BBB-BBB-BBB", "CCC-CCC-CCC", "DDD-DDD-DDD"]
        let controller = SearchController()
        controller.loadImported(seeds: codes, query: BuiltInPresets.necromancer.query)
        var pins = ResultPins()
        pins.toggle(codes[3])
        pins.toggle(codes[1])
        let visible = pins.ordered(controller.results).map(\.seed)
        XCTAssertEqual(visible, [codes[1], codes[3], codes[0], codes[2]])
        XCTAssertEqual(ResultNavigation.seed(from: codes[1], in: visible, offset: 1), codes[3])
        pins.toggle(codes[1])
        XCTAssertEqual(pins.ordered(controller.results).first?.seed, codes[3])
        XCTAssertEqual(controller.results.map(\.seed), codes)
    }

    func testScoutUsesTheLastRequestedSeed() async throws {
        let model = ScoutViewModel()
        model.scout("AAA-AAA-AAA", challenges: 0, query: nil)
        model.scout("2026-01-20", challenges: 0, query: nil)
        try await settle(model)
        XCTAssertEqual(model.world?.seed, "2026-01-20")
        XCTAssertEqual(model.requestedSeed, model.world?.seed)
    }

    private func settle(_ model: ScoutViewModel) async throws {
        let deadline = ContinuousClock.now + .seconds(10)
        while model.loading && ContinuousClock.now < deadline { try await Task.sleep(for: .milliseconds(15)) }
        XCTAssertFalse(model.loading)
        XCTAssertNil(model.error)
    }

    /// Exercise the actual workspace with a new, empty defaults suite.
    /// Optional captures are of this NSHostingView only, never the desktop.
    func testInitialWorkspace() async throws {
        let cluster = ClusterSession(deviceName: "Mac")
        defer { cluster.shutdown() }
        try await render(ContentView(cluster: cluster), "01-start", dark: false, both: true)
        try await render(ContentView(cluster: cluster), "08-small", dark: false, size: ContentView.minimumSize)
    }

    func testLoadedWorkspace() async throws {
        let cluster = ClusterSession(deviceName: "Mac")
        defer { cluster.shutdown() }
        let draft = BuiltInPresets.ringOfWealth.query
        try await render(ContentView(cluster: cluster), "03-preset", dark: true, query: draft)
        let sheet = try XCTUnwrap(RequirementSheet.open(rows: draft.requirements, key: 4))
        try await render(RequirementEditor(sheet: sheet, onCancel: {}, onSave: { _ in nil }),
                         "04-editor", dark: false, fit: true)
    }

    func testImportedScoutWorkspace() async throws {
        let cluster = ClusterSession(deviceName: "Mac")
        defer { cluster.shutdown() }
        let draft = SavedQuery(requirements: [
            try ItemRequirement(key: 1, item: nil, upgrade: 1, kind: .wand, upgradeMatch: .atLeast),
            try ItemRequirement(key: 2, item: nil, upgrade: 0, kind: .ring, upgradeMatch: .any),
        ], maximumDepth: 14, autoApplyTrinket: false)
        let request = try draft.searchRequest()
        let pool = ["IPF-FCN-FZC", "AAA-AAA-AAA", "ABC-DEF-GHI", "SRU-YSU-QHS", "EJG-GCD-VEN",
                    "TYR-CAD-BLU", "SRC-TAL-TWR", "AKE-RAK-SDY", "LAT-EDR-UNS", "TTA-GIR-DAS",
                    "ACD-FGA-JUT", "TIE-AJD-WER", "JID-UYE-BAC", "YAD-KUL-WER", "NOL-ZAT-AED"]
        let matches = try await ProductionSeedFinderEngine().filterSeeds(request, seeds: pool)
        let selected = try XCTUnwrap(matches.first)
        let controller = SearchController(cluster: cluster)
        controller.loadImported(seeds: matches, query: draft)
        controller.selectedSeed = selected
        let scout = ScoutViewModel()
        scout.scout(selected, challenges: 0, query: request, trinket: "none")
        try await settle(scout)
        XCTAssertEqual(scout.matches?.matchedRequirements, 2)
        let root = ContentView(cluster: cluster, controller: controller, scout: scout)
        try await render(root, "05-results", dark: true, query: draft)
        XCTAssertNil(scout.openMapDepth)
        scout.toggleMap(1)
        XCTAssertEqual(scout.openMapDepth, 1)
        try await render(root, "06-map", dark: false, query: draft)
        scout.toggleMap(1)
        XCTAssertNil(scout.openMapDepth)
        try await render(root, "07-compact", dark: false, query: draft, size: ContentView.minimumSize)
        scout.browser.filter = "wand"
        let found = try XCTUnwrap(scout.inventory).results(scout.browser)
        XCTAssertFalse(found.targets.isEmpty)
        XCTAssertTrue(found.floors.flatMap(\.rows).allSatisfy { $0.item.kind == .wand })
        try await render(root, "29-find", dark: false, query: draft)
        scout.browser = ScoutBrowserState(matchesOnly: true)
        let inventory = try XCTUnwrap(scout.inventory)
        let visibleMatches = inventory.results(scout.browser)
        XCTAssertEqual(visibleMatches.targets.count, 2)
        try await render(root, "30-matches", dark: true, query: draft, size: ContentView.minimumSize)
        let id = try XCTUnwrap(visibleMatches.targets.first)
        scout.browser.choose(id)
        try await render(root, "31-source", dark: false, query: draft)
        scout.browser = ScoutBrowserState(filter: "reward")
        try await render(root, "32-quests", dark: true, query: draft)
        scout.browser = ScoutBrowserState(filter: "transmutation")
        try await render(root, "33-order", dark: true, query: draft)
        scout.browser = ScoutBrowserState(filter: "chest")
        try await render(root.environment(\.seedGlassEnabled, false),
                         "34-sources", dark: false, query: draft, size: ContentView.minimumSize)
        scout.browser = ScoutBrowserState(filter: "no-such-item")
        try await render(root, "35-no-results", dark: false, query: draft)

    }

}

@MainActor
extension XCTestCase {
    func render(_ view: some View, _ name: String, dark: Bool, query: SavedQuery = .init(),
                size: CGSize = ContentView.initialSize, fit: Bool = false, both: Bool = false,
                prepare: () -> Void = {}) async throws {
        let capture = ProcessInfo.processInfo.environment["SEEDSEEKER_MAC_CAPTURES"] != nil
        for appearance in both || capture ? [dark, !dark] : [dark] {
            prepare()
            try await renderAppearance(view, name + (appearance ? "-dark" : "-light"), dark: appearance,
                                       query: query, proposed: size, fit: fit)
        }
    }

    private func renderAppearance(_ view: some View, _ name: String, dark: Bool,
                                  query: SavedQuery, proposed: CGSize, fit: Bool) async throws {
        _ = NSApplication.shared
        let suite = "WorkspaceTests.\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        defaults.set(QueryPersistence.encode(query), forKey: "savedQuery")
        // An invisible NSWindow has no compositor backdrop for Liquid Glass.
        // cacheDisplay omits whole subtrees under glass buttons. Exercise the
        // native materials in normal test runs and capture the opaque fallback.
        let directory = ProcessInfo.processInfo.environment["SEEDSEEKER_MAC_CAPTURES"]
        let host = NSHostingView(rootView: view.defaultAppStorage(defaults)
            .environment(\.seedGlassEnabled, directory == nil)
            .environment(\.appearsActive, true)
            .environment(\.colorScheme, dark ? .dark : .light)
            .frame(width: fit ? nil : proposed.width, height: fit ? nil : proposed.height)
            .background(Color.workspace))
        let size = fit ? NSIntegralRect(NSRect(origin: .zero, size: host.fittingSize)).size : proposed
        // A sheet’s ideal height can include a fractional point. Keep the
        // integral bitmap size instead of letting AppKit round it down again.
        if fit { host.sizingOptions = [] }
        let window = NSWindow(contentRect: NSRect(origin: .zero, size: size),
                              styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        window.contentView = host
        defer { window.contentView = nil }
        host.layoutSubtreeIfNeeded()
        try await Task.sleep(for: .milliseconds(320))
        host.layoutSubtreeIfNeeded()
        XCTAssertEqual(host.bounds.size, size)
        XCTAssertFalse(window.isVisible)
        guard let directory else { return }
        let output = URL(fileURLWithPath: directory, isDirectory: true)
        try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
        let rep = try XCTUnwrap(NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width) * 2,
            pixelsHigh: Int(size.height) * 2, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
            isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
        rep.size = size
        host.cacheDisplay(in: host.bounds, to: rep)
        let png = try XCTUnwrap(rep.representation(using: .png, properties: [:]))
        try png.write(to: output.appendingPathComponent(name + ".png"))
    }
}
