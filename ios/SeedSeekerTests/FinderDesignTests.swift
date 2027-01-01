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
        let menu = FinderDepth.stops.flatMap { FinderDepth.options(in: DungeonRegion.regionIndex(for: $0)) }
        XCTAssertEqual(menu, FloorLimits.options)
        XCTAssertTrue(menu.contains(20))
        XCTAssertEqual(FinderDepth.stops.map { DungeonRegion.regionName(for: $0) },
                       ["Sewers", "Prison", "Caves", "Dwarven City", "Demon Halls"])
        for name in ["Moonkeep", "Stargate", "AppIconPreview"] + (0..<5).map({ "Depth\($0)" }) {
            XCTAssertNil(UIImage(named: name))
        }
    }

    func testAccentPairTracksAppearanceAndPreservesTextContrast() {
        for (scheme, accent, foreground) in [(ColorScheme.light, 0x125331, 0xF3FFED), (.dark, 0x98EDA2, 0x102918)] {
            var environment = EnvironmentValues()
            environment.colorScheme = scheme
            func check(_ color: Color, _ expected: Int) -> Double {
                let resolved = color.resolve(in: environment)
                let rgb = [resolved.red, resolved.green, resolved.blue].map(Double.init)
                XCTAssertEqual(rgb.reduce(0) { $0 * 256 + Int(($1 * 255).rounded()) }, expected)
                XCTAssertEqual(resolved.opacity, 1)
                let linear = rgb.map { $0 <= 0.04045 ? $0 / 12.92 : pow(($0 + 0.055) / 1.055, 2.4) }
                return linear[0] * 0.2126 + linear[1] * 0.7152 + linear[2] * 0.0722
            }
            let a = check(AppTheme.accent, accent)
            let b = check(AppTheme.onAccent, foreground)
            XCTAssertGreaterThanOrEqual((max(a, b) + 0.05) / (min(a, b) + 0.05), 7)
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
        XCTAssertTrue(FinderResults.summary(of: original).contains("+3"))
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
                let host = UIHostingController(rootView: view
                    .environment(\.dynamicTypeSize, size)
                    .environment(\.colorScheme, width == 1024 ? .dark : .light))
                host.view.frame = CGRect(x: 0, y: 0, width: width, height: 812)
                host.view.setNeedsLayout()
                host.view.layoutIfNeeded()
                let fit = host.sizeThatFits(in: host.view.bounds.size)
                XCTAssertGreaterThan(fit.height, 0)
                XCTAssertLessThanOrEqual(fit.width, width + 1)
            }
        }
    }

    func testWideFinderWithImportedResultsInBothAppearances() async throws {
        let key = UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: key))
        let checkpoint = URL.temporaryDirectory.appendingPathComponent(key)
        defer {
            defaults.removePersistentDomain(forName: key)
            try? FileManager.default.removeItem(at: checkpoint)
        }
        let model = AppModel(defaults: defaults, checkpointURL: checkpoint)
        model.controller.loadImported(seeds: ["AAA-AAA-AAA", "ABC-DEF-GHI", "JKF-YZT-FBK"], query: model.query)
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        let parent = UIViewController()
        window.rootViewController = parent
        window.makeKeyAndVisible()
        defer { window.isHidden = true; window.rootViewController = nil }
        let host = UIHostingController(rootView: FinderFixture(model: model))
        host.traitOverrides.horizontalSizeClass = .regular
        parent.addChild(host)
        parent.view.addSubview(host.view)
        host.didMove(toParent: parent)
        host.view.frame = CGRect(x: 0, y: 0, width: 1024, height: 830)
        for light in [true, false] {
            host.overrideUserInterfaceStyle = light ? .light : .dark
            host.view.layoutIfNeeded()
            try await Task.sleep(for: .milliseconds(120))
            XCTAssertEqual(model.controller.results.count, 3)
            XCTAssertFalse(model.showResults, "Wide layouts shouldn't force the compact results page")
            XCTAssertLessThanOrEqual(host.sizeThatFits(in: host.view.bounds.size).width, 1025)
            let format = UIGraphicsImageRendererFormat()
            format.scale = 2
            let image = UIGraphicsImageRenderer(bounds: host.view.bounds, format: format).image { _ in
                host.view.drawHierarchy(in: host.view.bounds, afterScreenUpdates: true)
            }
            let name = light ? "Finder-tablet-light-fixture" : "Finder-tablet-dark-fixture"
            let attachment = XCTAttachment(uniformTypeIdentifier: "public.png", name: name + ".png",
                                           payload: try XCTUnwrap(image.pngData()), userInfo: nil)
            attachment.lifetime = .keepAlways
            add(attachment)
        }
    }
}

private struct FinderFixture: View {
    let model: AppModel
    @Namespace private var transition

    var body: some View {
        NavigationStack {
            FinderView(model: model, sheetZoom: transition).navigationBarTitleDisplayMode(.inline)
        }
        .tint(AppTheme.accent)
    }
}
