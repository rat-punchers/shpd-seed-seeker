// SPDX-License-Identifier: GPL-3.0-or-later
import XCTest
import AppKit
import SwiftUI
import SeedSeekerKit
@testable import SeedSeeker

final class ScoutBrowserTests: XCTestCase {
    private func inventory() throws -> ScoutInventory {
        let wand = try XCTUnwrap(ItemCatalog.findById("wand_disintegration"))
        let ring = try XCTUnwrap(ItemCatalog.findById("ring_wealth"))
        let duplicate = ScoutItem(item: wand, depth: 7, upgrade: 2, source: .wandmakerReward)
        let choices: [ScoutItem] = [
            duplicate, duplicate,
            ScoutItem(item: ring, depth: 11, upgrade: 0, effect: "Weakening", cursed: true,
                      source: .crystalChest, accessibility: .choice(group: 0, option: 0), secret: true),
            ScoutItem(item: wand, depth: 11, upgrade: 0, source: .crystalChest,
                      accessibility: .choice(group: 0, option: 1))
        ]
        let world = ScoutWorld(seed: "AAA-AAA-AAA", quests: [.init(variant: .rotberry, depth: 7)],
                               items: choices, feelings: [11: .dark])
        let marks = ScoutMatches(matched: [1, 3], matchedRequirements: 1, totalRequirements: 2,
                                 resinDonors: [1], excluded: [0])
        return ScoutInventory(world: world, marks: marks, levels: [1, 7, 11, 12])
    }

    func testFilterUsesOriginalIndicesAndWholeWorldChoices() throws {
        let index = try inventory()
        XCTAssertEqual(index.maps, [1, 7, 11])
        let hits = index.results(.init(filter: "WandMAKER  rotberry +2", matchesOnly: true))
        XCTAssertEqual(hits.targets, [.drop(1)])
        XCTAssertTrue(try XCTUnwrap(hits.floors.first?.rows.first).donor)
        let other = index.results(.init(filter: "weakening   SECRET  cave"))
        XCTAssertEqual(other.targets, [.drop(2)])
        XCTAssertTrue(try XCTUnwrap(other.floors.first?.rows.first).alternate)
        XCTAssertTrue(index.results(.init(filter: "secret", matchesOnly: true)).floors.isEmpty)
        XCTAssertTrue(try XCTUnwrap(index.results(.init(filter: "disintegration")).floors.first?.rows.first).excluded)
        XCTAssertEqual(index.results(.init(filter: "dark crystal")).targets, [.drop(2), .drop(3)])
    }

    func testExactFloorFindAndWrapAround() throws {
        let index = try inventory()
        XCTAssertEqual(index.results(.init(filter: "floor 1")).floors.map(\.id), [1])
        XCTAssertEqual(index.results(.init(filter: "F11 ring")).targets, [.drop(2)])
        XCTAssertEqual(index.results(.init(filter: "7 11")).targets.count, 4)
        let all = index.results(.init())
        XCTAssertEqual(all.targets, [.drop(1), .drop(3)])
        XCTAssertEqual(all.next(after: .drop(3), backwards: false), .drop(1))
        XCTAssertEqual(all.next(after: .drop(1), backwards: true), .drop(3))
        XCTAssertEqual(all.next(after: nil, backwards: true), .drop(3))
        XCTAssertNil(index.results(.init(filter: "unavailable")).next(after: nil, backwards: false))
    }

    func testTransmutationsRemainSeparateFromFloorItems() throws {
        let artifact = try XCTUnwrap(ItemCatalog.findById("ethereal_chains"))
        let world = ScoutWorld(seed: "AAA-AAA-AAA", items: [], trinketOrder: Array(ItemCatalog.trinkets.prefix(7)),
                               artifactDecks: [0: [artifact]])
        let marks = ScoutMatches(matched: [], matchedRequirements: 2, totalRequirements: 2,
                                 transmutedTrinkets: [1], transmutedArtifacts: [19: [0]])
        let index = ScoutInventory(world: world, marks: marks, levels: [1])
        let hits = index.results(.init(matchesOnly: true))
        XCTAssertTrue(hits.floors.allSatisfy { $0.isDeck && !$0.mapAvailable })
        XCTAssertEqual(hits.targets, [.artifact(0), .trinket(1)])
        XCTAssertEqual(index.results(.init(filter: "transmutation chains")).targets, [.artifact(0)])
        XCTAssertEqual(index.results(.init(filter: "F1")).floors.count, 0)
    }

    @MainActor func testGreenPairs() throws {
        for (appearance, fill, foreground) in [(NSAppearance.Name.aqua, 0x125331, 0xf3ffed),
                                                (.darkAqua, 0x98eda2, 0x102918)] {
            let style = try XCTUnwrap(NSAppearance(named: appearance))
            style.performAsCurrentDrawingAppearance {
                for (color, rgb) in [(Color.seedAccent, fill), (Color.onAccent, foreground)] {
                    guard let components = NSColor(color).usingColorSpace(.sRGB) else { return XCTFail("Missing sRGB components") }
                    XCTAssertEqual(components.redComponent, CGFloat(rgb >> 16) / 255, accuracy: 0.002)
                    XCTAssertEqual(components.greenComponent, CGFloat(rgb >> 8 & 255) / 255, accuracy: 0.002)
                    XCTAssertEqual(components.blueComponent, CGFloat(rgb & 255) / 255, accuracy: 0.002)
                }
            }
        }
    }
}
