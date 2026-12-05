// SPDX-License-Identifier: GPL-3.0-or-later
import AppIntents
import UIKit

struct AnalyzeScreenshotIntent: AppIntent {
    static let title: LocalizedStringResource = "Analyze Screenshot"
    static let description = IntentDescription(
        "Read dungeon seed codes from a Shattered Pixel Dungeon screenshot and open Analyze."
    )
    static let openAppWhenRun = true

    @Parameter(title: "Screenshot", description: "A PNG or JPEG screenshot of the hero stats window.")
    var screenshot: IntentFile

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        try ScreenshotInbox.save(imageData: screenshot.data)
        NotificationCenter.default.post(name: .seedSeekerPendingScreenshot, object: nil)
        return .result(dialog: "Opening Seed Seeker to read the screenshot.")
    }
}

struct SeedSeekerShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: AnalyzeScreenshotIntent(),
            phrases: [
                "Analyze dungeon screenshot in \(.applicationName)",
                "Read seed from screenshot in \(.applicationName)",
            ],
            shortTitle: "Analyze Screenshot",
            systemImageName: "photo.on.rectangle.angled"
        )
    }
}

extension Notification.Name {
    static let seedSeekerPendingScreenshot = Notification.Name("seedSeekerPendingScreenshot")
}
