// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI
import UIKit
import XCTest
@testable import SeedSeeker

@MainActor final class ScoutBetaTests: XCTestCase {
    private func withTempEnv(_ body: (UserDefaults, AppModel) throws -> Void) rethrows {
        let suiteName = "ScoutBetaTests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suiteName)!
        let checkpointURL = FileManager.default.temporaryDirectory
            .appendingPathComponent("\(suiteName).json")
        defer {
            defaults.removePersistentDomain(forName: suiteName)
            try? FileManager.default.removeItem(at: checkpointURL)
        }
        try body(defaults, AppModel(defaults: defaults, checkpointURL: checkpointURL))
    }

    private func makeTinyImage() -> UIImage {
        let renderer = UIGraphicsImageRenderer(size: CGSize(width: 4, height: 4))
        return renderer.image { context in
            UIColor.black.setFill()
            context.fill(CGRect(x: 0, y: 0, width: 4, height: 4))
        }
    }

    func testScreenshotHandoffForcesAnalyzeOnlyWhenClassicPreferred() {
        withTempEnv { defaults, betaModel in
            XCTAssertTrue(betaModel.usesScoutAnalyzeBeta)
            betaModel.openScreenshot(makeTinyImage())
            XCTAssertEqual(betaModel.tab, .scout)
            XCTAssertFalse(betaModel.forceScoutAnalyze)

            defaults.set(false, forKey: AppModel.scoutUsesAnalyzeBetaKey)
            let classicCheckpoint = FileManager.default.temporaryDirectory
                .appendingPathComponent("ScoutBetaTests.\(UUID().uuidString).json")
            defer { try? FileManager.default.removeItem(at: classicCheckpoint) }
            let classicModel = AppModel(defaults: defaults, checkpointURL: classicCheckpoint)
            XCTAssertFalse(classicModel.usesScoutAnalyzeBeta)
            classicModel.openScreenshot(makeTinyImage())
            XCTAssertEqual(classicModel.tab, .scout)
            XCTAssertTrue(classicModel.forceScoutAnalyze)

            // Stays forced while a scan sheet is active, then clears once idle.
            classicModel.endScoutAnalyzeHandoffIfIdle()
            XCTAssertTrue(classicModel.forceScoutAnalyze)
            classicModel.analyze.dismissScreenshot()
            classicModel.endScoutAnalyzeHandoffIfIdle()
            XCTAssertFalse(classicModel.forceScoutAnalyze)
        }
    }

    func testScoutResultInClassicModeClearsScreenshotHandoff() {
        withTempEnv { defaults, model in
            defaults.set(false, forKey: AppModel.scoutUsesAnalyzeBetaKey)
            model.openScreenshot(makeTinyImage())
            XCTAssertTrue(model.forceScoutAnalyze)

            model.scoutResult("AAA-AAA-AAA")
            XCTAssertEqual(model.tab, .scout)
            XCTAssertFalse(model.forceScoutAnalyze)
            XCTAssertEqual(model.scout.requestedSeed, "AAA-AAA-AAA")
            XCTAssertTrue(model.analyze.sessions.isEmpty)
        }
    }

    func testScoutResultInBetaModeUsesResultQueryChallengesAndTrinket() throws {
        try withTempEnv { _, model in
            let challenge = try XCTUnwrap(EngineInfo.shared.challengeNames.first)
            let exported = SavedQuery(
                requirements: [try ItemRequirement(key: 1, item: ItemCatalog.findById("wand_fireblast"), upgrade: 1, kind: .wand)],
                challenges: challenge.key
            )
            model.query.challenges = 0
            model.controller.loadImported(
                seeds: ["AAA-AAA-AAA"],
                query: exported,
                trinkets: ["mimic_tooth"]
            )

            model.scoutResult("AAA-AAA-AAA")
            XCTAssertEqual(model.tab, .scout)
            let session = try XCTUnwrap(model.analyze.active)
            XCTAssertEqual(session.seedInput, "AAA-AAA-AAA")
            XCTAssertEqual(session.challenges, [challenge.value])
            XCTAssertEqual(session.trinket, "mimic_tooth")
        }
    }

    func testSeedReportSpritesMapWorldAndHostingLayout() async throws {
        let session = AnalyzeSession(seed: "AAA-AAA-AAA")
        session.load()
        for _ in 0..<200 where session.loading {
            try await Task.sleep(for: .milliseconds(25))
        }
        XCTAssertNil(session.error)
        let report = try XCTUnwrap(session.report)
        let atlas = try XCTUnwrap(SpriteAtlas.bundled)

        let identities = try XCTUnwrap(report.identities)
        for entry in identities.scrolls + identities.potions + identities.rings {
            XCTAssertNotNil(
                atlas.inspectionSprite(spriteIndex: entry.spriteIndex, icon: entry.icon, pointSize: 24, layer: .whole),
                "Missing identity sprite for \(entry.name)"
            )
        }
        for floor in report.floors {
            for item in floor.items where AnalyzeReportHelpers.isListed(item) {
                XCTAssertNotNil(
                    atlas.inspectionSprite(spriteIndex: item.spriteIndex, icon: item.icon, pointSize: 24, layer: .whole),
                    "Missing floor sprite for \(item.id) on floor \(floor.depth)"
                )
            }
        }
        XCTAssertNil(AnalyzeReportHelpers.feelingLabel(nil))
        XCTAssertNil(AnalyzeReportHelpers.feelingLabel("none"))
        XCTAssertEqual(AnalyzeReportHelpers.feelingLabel("dark"), "Dark floor")

        let world = try XCTUnwrap(session.mapWorld)
        if let gems = report.ringGems {
            XCTAssertEqual(world.ringGems.ordinals, gems)
        }

        // Lay out AnalyzeWorkspace and AppSettingsView in real hosting controllers
        // so SwiftUI rendering and ForEach identity checks execute in the simulator.
        let model = AnalyzeModel()
        model.sessions = [session]
        model.activeID = session.id
        for rootView in [AnyView(AnalyzeWorkspace(model: model)), AnyView(AppSettingsView())] {
            let host = UIHostingController(rootView: rootView)
            host.view.frame = CGRect(x: 0, y: 0, width: 375, height: 812)
            host.view.setNeedsLayout()
            host.view.layoutIfNeeded()
        }
    }
}
