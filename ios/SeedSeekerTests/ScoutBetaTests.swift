// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI
import UIKit
import XCTest
@testable import SeedSeeker

@MainActor final class ScoutBetaTests: XCTestCase {
    private func withTempEnv(_ body: @MainActor (UserDefaults, AppModel) async throws -> Void) async rethrows {
        let suiteName = "ScoutBetaTests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suiteName)!
        let checkpointURL = FileManager.default.temporaryDirectory
            .appendingPathComponent("\(suiteName).json")
        defer {
            defaults.removePersistentDomain(forName: suiteName)
            try? FileManager.default.removeItem(at: checkpointURL)
        }
        try await body(defaults, AppModel(defaults: defaults, checkpointURL: checkpointURL))
    }

    private func makeTinyImage(size: CGSize = CGSize(width: 4, height: 4)) -> UIImage {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        return UIGraphicsImageRenderer(size: size, format: format).image { context in
            UIColor.black.setFill()
            context.fill(CGRect(origin: .zero, size: size))
        }
    }

    private func waitUntilLoaded(_ session: AnalyzeSession) async throws {
        for _ in 0..<240 where session.loading {
            try await Task.sleep(for: .milliseconds(25))
        }
    }

    func testScreenshotHandoffForcesAnalyzeOnlyWhenClassicPreferred() async {
        await withTempEnv { defaults, betaModel in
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

            classicModel.endScoutAnalyzeHandoffIfIdle()
            XCTAssertTrue(classicModel.forceScoutAnalyze)
            classicModel.analyze.dismissScreenshot()
            classicModel.endScoutAnalyzeHandoffIfIdle()
            XCTAssertFalse(classicModel.forceScoutAnalyze)
        }
    }

    func testScoutResultInClassicModeClearsScreenshotHandoff() async {
        await withTempEnv { defaults, model in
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

    func testScoutResultInBetaModeUsesSharedResultsTabAndForwardsQuery() async throws {
        try await withTempEnv { _, model in
            let challenge = try XCTUnwrap(EngineInfo.shared.challengeNames.first)
            let exported = SavedQuery(
                requirements: [try ItemRequirement(key: 1, item: ItemCatalog.findById("wand_fireblast"), upgrade: 1, kind: .wand)],
                challenges: challenge.key
            )
            model.query.challenges = 0
            model.controller.loadImported(
                seeds: ["AAA-AAA-AAA", "AAA-AAA-AAB"],
                query: exported,
                trinkets: ["mimic_tooth", nil]
            )

            model.scoutResult("AAA-AAA-AAA")
            XCTAssertEqual(model.tab, .scout)
            let session = try XCTUnwrap(model.analyze.active)
            XCTAssertTrue(session.isResultsTab)
            XCTAssertEqual(session.seedInput, "AAA-AAA-AAA")
            XCTAssertEqual(session.challenges, [challenge.value])
            XCTAssertEqual(session.trinket, "mimic_tooth")
            XCTAssertNotNil(session.queryJSON)
            try await waitUntilLoaded(session)
            XCTAssertNotNil(session.report?.query)

            // Stepping to the next Finder result replaces the shared Results tab in place.
            model.scoutResult("AAA-AAA-AAB")
            XCTAssertEqual(model.analyze.sessions.count, 1)
            XCTAssertEqual(model.analyze.active?.seedInput, "AAA-AAA-AAB")
            XCTAssertEqual(model.analyze.active?.trinket, "none")
        }
    }

    func testSessionPersistenceNeighborCloseAndSeedDeepLinks() async throws {
        try await withTempEnv { defaults, model in
            model.analyze.open(seeds: ["AAA-AAA-AAA", "AAA-AAA-AAB", "AAA-AAA-AAC"])
            XCTAssertEqual(model.analyze.sessions.count, 3)
            let middle = model.analyze.sessions[1]
            let right = model.analyze.sessions[2]
            model.analyze.select(middle.id)
            model.analyze.close(middle.id)
            XCTAssertEqual(model.analyze.activeID, right.id, "Closing a middle tab focuses its right neighbor")

            let restored = AnalyzeModel(defaults: defaults, restoreSaved: true)
            XCTAssertEqual(restored.sessions.map(\.seedInput), ["AAA-AAA-AAA", "AAA-AAA-AAC"])
            XCTAssertEqual(restored.active?.seedInput, "AAA-AAA-AAC")

            let link = AnalyzeSeedLink(
                seed: "FVX-YTN-SLC",
                challenges: ["into_darkness", "barren_land"],
                lorePages: true,
                trinket: "mimic_tooth"
            )
            let url = try XCTUnwrap(link.webURL)
            XCTAssertEqual(AnalyzeSeedLink.parse(url), link)
            let legacy = try XCTUnwrap(URL(string: "https://seedseeker.nerdcoder.xyz/?scout=AAA-AAA-AAA"))
            XCTAssertEqual(AnalyzeSeedLink.parse(legacy)?.seed, "AAA-AAA-AAA")

            model.open(url)
            XCTAssertEqual(model.tab, .scout)
            XCTAssertEqual(model.analyze.active?.seedInput, "FVX-YTN-SLC")
            XCTAssertEqual(model.analyze.active?.lorePages, true)
            XCTAssertEqual(model.analyze.active?.challenges, ["barren_land", "into_darkness"])
            XCTAssertEqual(model.analyze.active?.trinket, "mimic_tooth")
        }
    }

    func testReportDecodingAssetsMapLorePagesAndOcrNormalization() async throws {
        let session = AnalyzeSession(seed: "AAA-AAA-AAA")
        session.load()
        try await waitUntilLoaded(session)
        XCTAssertNil(session.error)
        let report = try XCTUnwrap(session.report)
        let atlas = try XCTUnwrap(SpriteAtlas.bundled)

        // Verify newly decoded schema fields are present on AAA-AAA-AAA.
        XCTAssertTrue(report.floors.contains { ($0.encounters ?? []).isEmpty == false })
        XCTAssertTrue(report.floors.flatMap(\.items).contains { $0.ranges != nil })
        let impQuest = try XCTUnwrap(report.quests?.first { $0.quest == "imp" })
        XCTAssertTrue((impQuest.slots ?? []).contains { $0.levelRule != nil && $0.candidates != nil })

        // Verify all 5 boss sprites, quest NPCs, dungeon icons, and 16x20 alchemy pots load.
        for (depth, spec) in AnalyzeArt.bossFilms {
            let rect = spec.frameRect(at: 0)
            let crop = LevelMapAssetStore.shared.crop(assetID: spec.assetID, x: rect.x, y: rect.y, width: rect.w, height: rect.h)
                ?? AnalyzeBundleAssets.shared.crop(fileName: spec.assetID, x: rect.x, y: rect.y, width: rect.w, height: rect.h)
            XCTAssertNotNil(crop, "Missing boss sprite for floor \(depth) (\(spec.assetID))")
        }
        for (_, spec) in AnalyzeArt.questNPCs {
            let rect = spec.frameRect(at: 0)
            XCTAssertNotNil(
                LevelMapAssetStore.shared.crop(assetID: spec.assetID, x: rect.x, y: rect.y, width: rect.w, height: rect.h),
                "Missing embedded asset \(spec.assetID)"
            )
        }
        for kind in [AnalyzeDungeonIcon.Kind.catalog, .challengeOff, .challengeOn, .stairs, .feeling(.dark)] {
            let r = kind.rect
            XCTAssertNotNil(
                AnalyzeBundleAssets.shared.crop(fileName: "dungeon-icons.png", x: r.x, y: r.y, width: r.w, height: r.h),
                "Missing dungeon-icons crop for \(kind)"
            )
        }
        for depth in [1, 6, 11, 16, 21] {
            let pot = try XCTUnwrap(AnalyzeArt.alchemyPotImage(depth: depth), "Missing alchemy pot for floor \(depth)")
            XCTAssertEqual(pot.width, 16)
            XCTAssertEqual(pot.height, 20)
        }

        // Verify fadeSecrets renders cleanly on a real floor map.
        let mapReq = LevelMapRequest(seed: "AAA-AAA-AAA", depth: 2, challenges: 0, lorePages: false, selectedTrinket: nil)
        let bundle = try await LevelMapClient.shared.load(mapReq)
        let viewport = MapViewport(frame: CGRect(x: 0, y: 0, width: 320, height: 320))
        viewport.update(bundle: bundle, request: mapReq, secrets: false, fadeSecrets: true,
                        animated: false, reduceMotion: true, expanded: true,
                        label: "Floor 2", navigate: { _ in })
        viewport.draw(viewport.bounds)

        // Verify inspectionSprite cache returns the exact cached CGImage instance.
        let identities = try XCTUnwrap(report.identities)
        for entry in identities.scrolls + identities.potions + identities.rings {
            let first = try XCTUnwrap(atlas.inspectionSprite(spriteIndex: entry.spriteIndex, icon: entry.icon, pointSize: 24, layer: .whole))
            let second = try XCTUnwrap(atlas.inspectionSprite(spriteIndex: entry.spriteIndex, icon: entry.icon, pointSize: 24, layer: .whole))
            XCTAssertTrue(first === second)
        }

        // LevelMapRequest encodes lorePages when true and distinguishes location.
        let plain = LevelMapRequest(seed: "AAA-AAA-AAA", depth: 1, challenges: 0, lorePages: false, selectedTrinket: nil)
        let lore = LevelMapRequest(seed: "AAA-AAA-AAA", depth: 1, challenges: 0, lorePages: true, selectedTrinket: nil)
        XCTAssertFalse(plain.hasSameLocation(as: lore))
        let encodedLore = String(decoding: try lore.encoded(), as: UTF8.self)
        XCTAssertTrue(encodedLore.contains("\"lorePages\":true"))

        // OCR downscales oversized images to maxImageSide.
        let huge = makeTinyImage(size: CGSize(width: 4000, height: 2000))
        let normalized = try XCTUnwrap(SeedOcrClient.normalizedCGImage(from: huge))
        XCTAssertEqual(normalized.width, SeedOcrClient.maxImageSide)
        XCTAssertEqual(normalized.height, 1600)

        // Verify activeFloorDepth tracks the deepest banner at or above the scroll top.
        XCTAssertNil(AnalyzeReportHelpers.activeFloorDepth(bannerTops: [1: 240, 2: 520]))
        XCTAssertEqual(AnalyzeReportHelpers.activeFloorDepth(bannerTops: [1: 0, 2: 260]), 1)
        XCTAssertEqual(AnalyzeReportHelpers.activeFloorDepth(bannerTops: [1: -44, 2: 8, 3: 310]), 2)
        XCTAssertEqual(AnalyzeReportHelpers.activeFloorDepth(bannerTops: [4: 0, 5: 140]), 4)

        // Verify alchemy pot extraction and map header layout.
        let potFloor = try XCTUnwrap(report.floors.first { !AnalyzeReportHelpers.alchemyPots(for: $0, in: report).isEmpty })
        let pots = AnalyzeReportHelpers.alchemyPots(for: potFloor, in: report)
        XCTAssertTrue(AnalyzeReportHelpers.alchemyPotDescription(pots).contains("Alchemy pot"))

        // Layout pass on both iPhone (375pt) and iPad (1024pt) widths.
        let model = AnalyzeModel(defaults: nil)
        model.sessions = [session]
        model.activeID = session.id
        let sampleItem = try XCTUnwrap(report.floors.flatMap(\.items).first)
        let views: [AnyView] = [
            AnyView(AnalyzeWorkspace(model: model)),
            AnyView(AnalyzeMapHeader(depth: potFloor.depth, branch: 0, title: "Floor \(potFloor.depth)", feeling: .secrets, alchemyPots: pots, onClose: {})),
            AnyView(AnalyzeMapHeader(depth: 13, branch: 1, title: "Crystal Mine · Floor 13", feeling: nil, alchemyPots: [], onClose: {})),
            AnyView(AnalyzeDetailSheet(target: .item(sampleItem, ringGems: session.ringGems))),
            AnyView(AnalyzeDetailSheet(target: .impStatue)),
            AnyView(AnalyzeRewardDistributionSheet(quest: impQuest, ringGems: session.ringGems)),
            AnyView(ScreenshotScanDialog(scan: .error(title: "No seed found", message: "Try again"), onAnalyze: { _ in }, onDismiss: {}, onPickAnother: {})),
            AnyView(AppSettingsView()),
        ]
        for width in [375.0, 1024.0] {
            for view in views {
                let host = UIHostingController(rootView: view)
                host.view.frame = CGRect(x: 0, y: 0, width: width, height: 812)
                host.view.setNeedsLayout()
                host.view.layoutIfNeeded()
            }
        }
    }

    func testScrollToFloorLandsBannerAtTopAndLeavesContentUncovered() async throws {
        let session = AnalyzeSession(seed: "AAA-AAA-AAA")
        session.load()
        try await waitUntilLoaded(session)

        var jump: ((Int) -> Void)?
        var latestBanners: [Int: CGFloat] = [:]
        var latestContents: [Int: CGFloat] = [:]

        let view = SeedReportView(session: session, onPersist: {}) { jumpFn, banners, contents in
            jump = jumpFn
            latestBanners = banners
            latestContents = contents
        }
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let host = UIHostingController(rootView: view)
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 375, height: 812)
        window.rootViewController = host
        window.makeKeyAndVisible()
        defer { window.isHidden = true; window.rootViewController = nil }

        try await Task.sleep(for: .milliseconds(300))
        let doJump = try XCTUnwrap(jump, "SeedReportView did not mount floor banners")

        for depth in [1, 5, 10, 15, 3, 20, 1] {
            doJump(depth)
            try await Task.sleep(for: .milliseconds(500))
            let bannerY = try XCTUnwrap(latestBanners[depth], "Floor \(depth) banner not visible after jump")
            let contentY = try XCTUnwrap(latestContents[depth], "Floor \(depth) content not visible after jump")
            XCTAssertLessThanOrEqual(abs(bannerY), 4, "Floor \(depth) banner misaligned: bannerY=\(bannerY), contentY=\(contentY)")
            XCTAssertGreaterThanOrEqual(contentY, 50, "Floor \(depth) content tucked under sticky banner: bannerY=\(bannerY), contentY=\(contentY)")
        }
    }
}
