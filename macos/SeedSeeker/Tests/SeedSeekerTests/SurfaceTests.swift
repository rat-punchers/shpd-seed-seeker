// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import XCTest
import SeedSeekerKit
@testable import SeedSeeker

@MainActor
final class SurfaceTests: XCTestCase {
    func testFloorFilterPreservesRoomGroupsAcrossDocuments() throws {
        let floor = FloorRequirement(depth: 17, feeling: "dark", rooms: ["library"], anyRooms: ["garden", "secret_garden"])
        XCTAssertTrue(Set(floor.rooms + floor.anyRooms).isSubset(of: Set(EngineInfo.shared.roomTypes)))
        var query = SavedQuery(maximumDepth: 4)
        FloorEditor.save(floor, replacing: 17, in: &query)
        XCTAssertEqual(query.maximumDepth, 17)
        let available = FloorEditor.depths(excluding: query.floorRequirements)
        XCTAssertFalse(available.contains(17))
        XCTAssertTrue(available.allSatisfy { $0 % 5 != 0 })
        let roundtrip = try ResultsExport.decode(ResultsExport.queryDocument(for: query))
        XCTAssertEqual(roundtrip.query.floorRequirements, [floor])
        let replacement = FloorRequirement(depth: 22, feeling: "none")
        FloorEditor.save(replacement, replacing: 17, in: &query)
        XCTAssertEqual(query.floorRequirements, [replacement])
        XCTAssertEqual(query.maximumDepth, 22)
        FloorEditor.save(floor, replacing: 17, in: &query)
        FloorEditor.save(replacement, replacing: 17, in: &query)
        XCTAssertEqual(query.floorRequirements, [floor, replacement])
        FloorEditor.save(.init(depth: 8), replacing: 17, in: &query)
        XCTAssertEqual(query.floorRequirements, [floor, replacement])
    }

    func testMapButtonsRespectGestureBounds() {
        let viewport = MapViewport()
        let controls = MapControls()
        controls.viewport = viewport
        controls.zoom(by: 1.5)
        XCTAssertEqual(viewport.zoom, 1.5)
        controls.zoom(by: 10)
        XCTAssertEqual(viewport.zoom, 8)
        controls.zoom(by: 0)
        XCTAssertEqual(viewport.zoom, 1)
        controls.zoom(by: 0.5)
        XCTAssertEqual(viewport.zoom, 1)
    }

    func testIdentitiesAndMap() async throws {
        let world = try await ProductionSeedFinderEngine().scoutSeed("IPF-FCN-FZC", challenges: 0)
        let mappings = try XCTUnwrap(world.itemMappings)
        let last = try XCTUnwrap(mappings.rings.last)
        let rows = SeedInfoView.entries(mappings, category: "Rings", filter: last.name.uppercased())
        XCTAssertEqual(rows.last?.index, mappings.rings.count - 1)
        XCTAssertEqual(rows.last?.item, last)
        XCTAssertTrue(SeedInfoView.entries(mappings, category: "All", filter: last.appearance).contains { $0.item == last })
        try await render(SeedInfoView(seed: world.seed, mappings: mappings), "19-identities", dark: false,
                         fit: true)
        let floors = EngineInfo.shared.levelMapDepths.sorted()
        try await render(ExpandedLevelMapView(world: world, initialDepth: 2, floors: floors, initialBranch: 0,
                                              initialSecrets: true, challenges: 0, changingTrinket: false, onSelectTrinket: { _ in }),
                         "20-map", dark: true, size: .init(width: 926, height: 650))
    }

    func testQueryTools() async throws {
        let draft = BuiltInPresets.ringOfWealth.query
        let floor = try XCTUnwrap(draft.floorRequirements.first)
        try await render(FloorEditor(query: .constant(draft), floor: floor), "21-floor-filter", dark: false,
                         fit: true)
        try await render(SavePresetSheet(query: draft, presets: [], save: { _ in }), "22-save", dark: true,
                         fit: true)
        try await render(ShareQuerySheet(query: draft, resultsQuery: BuiltInPresets.disintegrate.query, count: 37),
                         "23-share", dark: false, fit: true)
        try await render(BlanketHelp(), "24-blankets", dark: true, fit: true)
        let sheet = try XCTUnwrap(RequirementSheet.open(rows: draft.requirements, blanket: true))
        try await render(RequirementEditor(sheet: sheet, onCancel: {}, onSave: { _ in nil }),
                         "25-blanket-editor", dark: true, fit: true)
    }

    func testUtilityWindows() async throws {
        try await render(ChallengesSettingsView(), "26-settings", dark: false, fit: true)
        try await render(WorkspaceGuide(), "27-shortcuts", dark: true, fit: true)
        try await render(AboutView(), "28-licenses", dark: false, fit: true)
    }
}
