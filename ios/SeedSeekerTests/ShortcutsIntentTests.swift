// SPDX-License-Identifier: GPL-3.0-or-later
import AppIntents
import SeedSeekerKit
import SwiftUI
import UIKit
import UniformTypeIdentifiers
import XCTest
@testable import SeedSeeker

@MainActor final class ShortcutsIntentTests: XCTestCase {
    func testShareExtensionConsumesOnlyTheChosenImageSource() throws {
        let inbox = try XCTUnwrap(URL(string: "seedseeker://analyze-screenshot?source=inbox"))
        let other = try XCTUnwrap(URL(string: "seedseeker://analyze"))
        XCTAssertFalse(ScreenshotInbox.allowsPasteboard(from: inbox))
        XCTAssertFalse(ScreenshotInbox.allowsPasteboard(from: other))
        XCTAssertTrue(ScreenshotInbox.allowsPasteboard(from: ScreenshotInbox.analyzeURL))
    }

    func testShortcutGuideMatchesTheSelectedTriggerAndIntent() {
        var recipe = ScreenshotShortcutRecipe()
        for trigger in ScreenshotShortcutRecipe.Trigger.allCases {
            recipe.trigger = trigger
            let prefix = trigger == .controlCenter ? ["Hide Control Center", "Wait"] : []
            recipe.destination = .peek
            XCTAssertEqual(recipe.steps.map { $0.action }, prefix + ["Take Screenshot", "Peek Seed from Screenshot"])
            recipe.destination = .report
            XCTAssertEqual(recipe.steps.map { $0.action }, prefix + ["Take Screenshot", "Analyze Screenshot"])
        }
    }

    private func renderSystemFontScreenshot(text: String) -> Data {
        let size = CGSize(width: 760, height: 180)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let image = UIGraphicsImageRenderer(size: size, format: format).image { ctx in
            UIColor(white: 0.16, alpha: 1).setFill()
            ctx.fill(CGRect(origin: .zero, size: size))
            let attrs: [NSAttributedString.Key: Any] = [
                .font: UIFont.monospacedSystemFont(ofSize: 34, weight: .bold),
                .foregroundColor: UIColor.white,
            ]
            NSString(string: text).draw(at: CGPoint(x: 36, y: 66), withAttributes: attrs)
        }
        return image.pngData()!
    }

    private func waitUntilLoaded(_ session: AnalyzeSession) async throws {
        for _ in 0..<240 where session.loading {
            try await Task.sleep(for: .milliseconds(25))
        }
    }

    func testVisionLineExtractionAndSystemFontFallback() async throws {
        let lines = [
            "LEVEL 1 HUNTRESS",
            "Dungeon Seed",
            "JKF-YZT-FBK",
            "015-8AA-AAA",
            "NOT-A-SEED-1234",
            "JKF-YZT-FBK",
        ]
        XCTAssertEqual(
            SeedOcrClient.extractSeedCodes(fromVisionLines: lines),
            ["JKF-YZT-FBK", "OIS-BAA-AAA"]
        )

        // System-font screenshot misses pixel-glyph OCR and succeeds via Vision fallback.
        let data = renderSystemFontScreenshot(text: "Dungeon Seed  JKF-YZT-FBK")
        let image = try XCTUnwrap(UIImage(data: data))
        let seeds = try await SeedOcrClient.recognize(image)
        XCTAssertEqual(seeds.map(\.code), ["JKF-YZT-FBK"])
        XCTAssertNotNil(seeds.first?.cropImage)
    }

    func testPendingScreenshotAndSeedInboxAutoOpenInAnalyze() async throws {
        _ = ScreenshotInbox.takePendingScreenshot()
        _ = ScreenshotInbox.takePendingSeed()
        defer {
            _ = ScreenshotInbox.takePendingScreenshot()
            _ = ScreenshotInbox.takePendingSeed()
        }

        let suiteName = "ShortcutsIntentTests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suiteName)!
        let checkpointURL = FileManager.default.temporaryDirectory.appendingPathComponent("\(suiteName).json")
        defer {
            defaults.removePersistentDomain(forName: suiteName)
            try? FileManager.default.removeItem(at: checkpointURL)
        }
        let model = AppModel(defaults: defaults, checkpointURL: checkpointURL)

        // 1. Auto-analyze single detected seed from Shortcut screenshot inbox.
        let data = renderSystemFontScreenshot(text: "Dungeon Seed  JKF-YZT-FBK")
        try ScreenshotInbox.save(imageData: data, autoAnalyzeSingle: true)
        model.consumePendingScreenshot()
        for _ in 0..<120 where model.analyze.sessions.isEmpty {
            try await Task.sleep(for: .milliseconds(25))
        }
        let session = try XCTUnwrap(model.analyze.active)
        XCTAssertEqual(model.tab, .scout)
        XCTAssertNil(model.analyze.screenshotScan)
        XCTAssertEqual(session.seedInput, "JKF-YZT-FBK")
        try await waitUntilLoaded(session)
        XCTAssertEqual(session.report?.seed.code, "JKF-YZT-FBK")

        // 2. Direct pending seed handoff opens directly in Analyze.
        try ScreenshotInbox.savePendingSeed("AAA-AAA-AAA")
        model.consumePendingScreenshot()
        XCTAssertEqual(model.analyze.active?.seedInput, "AAA-AAA-AAA")
    }

    func testShortcutsIntentsAndPeekSnippet() async throws {
        defer {
            _ = ScreenshotInbox.takePendingScreenshot()
            _ = ScreenshotInbox.takePendingSeed()
        }

        var screenshotNotifications = 0
        let observer = NotificationCenter.default.addObserver(
            forName: .seedSeekerPendingScreenshot,
            object: nil,
            queue: .main
        ) { _ in
            screenshotNotifications += 1
        }
        defer { NotificationCenter.default.removeObserver(observer) }

        let data = renderSystemFontScreenshot(text: "Dungeon Seed  JKF-YZT-FBK")

        var screenshotIntent = AnalyzeScreenshotIntent()
        screenshotIntent.screenshot = IntentFile(data: data, filename: "screenshot.png", type: .png)
        _ = try await screenshotIntent.perform()
        XCTAssertEqual(screenshotNotifications, 1)

        var seedIntent = AnalyzeSeedIntent()
        seedIntent.seed = "jkf yzt fbk"
        _ = try await seedIntent.perform()
        XCTAssertEqual(screenshotNotifications, 2)

        var peekIntent = PeekSeedFromScreenshotIntent()
        peekIntent.screenshot = IntentFile(data: data, filename: "screenshot.png", type: .png)
        let peekResult = try await peekIntent.perform()
        XCTAssertEqual(peekResult.value, "JKF-YZT-FBK")

        let report = try await SeedReportClient.shared.load(SeedReportRequest(seed: "JKF-YZT-FBK"))
        let summary = QuickAnalyzeSummary.build(from: report)
        XCTAssertEqual(summary.seedCode, "JKF-YZT-FBK")
        XCTAssertTrue(summary.spokenDialog.contains("JKF-YZT-FBK"))

        let preview = try XCTUnwrap(UIImage(data: data))
        for view in [
            AnyView(QuickAnalyzeSnippetView(summary: summary)),
            AnyView(QuickAnalyzeSnippetView(summary: nil)),
            AnyView(ShortcutsGuideView()),
            AnyView(ScreenshotScanDialog(
                scan: .error(title: "No seed found", message: "Try again.", preview: preview),
                onAnalyze: { _ in },
                onDismiss: {},
                onPickAnother: {}
            )),
        ] {
            let host = UIHostingController(rootView: view)
            host.view.frame = CGRect(x: 0, y: 0, width: 375, height: 600)
            host.view.setNeedsLayout()
            host.view.layoutIfNeeded()
        }
    }
}
