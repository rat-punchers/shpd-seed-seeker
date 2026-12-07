// SPDX-License-Identifier: GPL-3.0-or-later
import AppIntents
import SeedSeekerKit
import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// Primary Shortcuts action: accepts a screenshot from Take Screenshot (or falls back
/// to the clipboard image), saves it to the inbox, and opens Seed Seeker to Analyze.
struct AnalyzeScreenshotIntent: AppIntent {
    static let title: LocalizedStringResource = "Analyze Screenshot"
    static let description = IntentDescription(
        "Read the dungeon seed from a Shattered Pixel Dungeon screenshot (or clipboard) and open Analyze in Seed Seeker.",
        categoryName: "Analyze"
    )
    static let openAppWhenRun = true

    @Parameter(
        title: "Screenshot",
        description: "Screenshot image from Take Screenshot, Photos, or Clipboard.",
        supportedContentTypes: [.image],
        inputConnectionBehavior: .connectToPreviousIntentResult
    )
    var screenshot: IntentFile?

    static var parameterSummary: some ParameterSummary {
        Summary("Analyze \(\.$screenshot) in Seed Seeker")
    }

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        guard let imageData = ScreenshotIntentResolver.resolveImageData(from: screenshot) else {
            return .result(
                dialog: "No screenshot provided. Connect Take Screenshot to Analyze Screenshot in Shortcuts, or copy a screenshot first."
            )
        }
        try ScreenshotInbox.save(imageData: imageData, autoAnalyzeSingle: true)
        NotificationCenter.default.post(name: .seedSeekerPendingScreenshot, object: nil)
        return .result(dialog: "Opening Seed Seeker to analyze the screenshot.")
    }
}

/// Background Shortcuts action: runs OCR and native seed analysis without leaving the
/// game, showing a summary popup and returning the recognized seed code.
struct PeekSeedFromScreenshotIntent: AppIntent {
    static let title: LocalizedStringResource = "Peek Seed from Screenshot"
    static let description = IntentDescription(
        "Read the dungeon seed from a screenshot with OCR and show a quick summary popup without leaving the game.",
        categoryName: "Analyze"
    )
    static let openAppWhenRun = false

    @Parameter(
        title: "Screenshot",
        description: "Screenshot image from Take Screenshot, Photos, or Clipboard.",
        supportedContentTypes: [.image],
        inputConnectionBehavior: .connectToPreviousIntentResult
    )
    var screenshot: IntentFile?

    static var parameterSummary: some ParameterSummary {
        Summary("Peek seed from \(\.$screenshot)")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<String?> & ProvidesDialog & ShowsSnippetView {
        guard let image = await MainActor.run(body: { ScreenshotIntentResolver.resolveImage(from: screenshot) }) else {
            let message = "No screenshot provided. Connect Take Screenshot to Peek Seed from Screenshot in Shortcuts, or copy a screenshot first."
            return .result(
                value: nil,
                dialog: IntentDialog(stringLiteral: message),
                view: QuickAnalyzeSnippetView(summary: nil, errorMessage: message)
            )
        }

        let seeds = try await SeedOcrClient.recognize(image)
        guard let first = seeds.first else {
            let message = "No dungeon seed found. Make sure the hero stats window is visible."
            return .result(
                value: nil,
                dialog: IntentDialog(stringLiteral: message),
                view: QuickAnalyzeSnippetView(summary: nil, errorMessage: message)
            )
        }

        let report = try await SeedReportClient.shared.load(SeedReportRequest(seed: first.code))
        let summary = QuickAnalyzeSummary.build(from: report)
        return .result(
            value: summary.seedCode,
            dialog: IntentDialog(stringLiteral: summary.spokenDialog),
            view: QuickAnalyzeSnippetView(summary: summary)
        )
    }
}

/// Opens a text seed code or daily date directly in Seed Seeker's Analyze tab.
struct AnalyzeSeedIntent: AppIntent {
    static let title: LocalizedStringResource = "Analyze Seed Code"
    static let description = IntentDescription(
        "Open a Shattered Pixel Dungeon seed code or daily date in Seed Seeker's Analyze tab.",
        categoryName: "Analyze"
    )
    static let openAppWhenRun = true

    @Parameter(
        title: "Seed Code",
        description: "A seed code (XXX-XXX-XXX) or daily date (YYYY-MM-DD)."
    )
    var seed: String

    static var parameterSummary: some ParameterSummary {
        Summary("Analyze seed code \(\.$seed) in Seed Seeker")
    }

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let formatted = SeedCode.formatInput(seed)
        guard SeedCode.isScoutable(formatted) else {
            return .result(dialog: "Enter a valid XXX-XXX-XXX seed code or YYYY-MM-DD daily date.")
        }
        try ScreenshotInbox.savePendingSeed(formatted)
        NotificationCenter.default.post(name: .seedSeekerPendingScreenshot, object: nil)
        return .result(dialog: "Opening \(formatted) in Seed Seeker.")
    }
}

/// Shared image resolver for Shortcuts intents: uses the piped `IntentFile` when
/// supplied, otherwise falls back to an image copied to the system clipboard.
@MainActor enum ScreenshotIntentResolver {
    static func resolveImageData(from file: IntentFile?) -> Data? {
        if let data = file?.data, !data.isEmpty {
            return data
        }
        guard let clip = UIPasteboard.general.image else { return nil }
        return clip.pngData() ?? clip.jpegData(compressionQuality: 0.95)
    }

    static func resolveImage(from file: IntentFile?) -> UIImage? {
        if let data = file?.data, let image = UIImage(data: data) {
            return image
        }
        return UIPasteboard.general.image
    }
}

struct SeedSeekerShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: AnalyzeScreenshotIntent(),
            phrases: [
                "Analyze screenshot in \(.applicationName)",
                "Analyze dungeon screenshot in \(.applicationName)",
                "Read seed from screenshot in \(.applicationName)",
            ],
            shortTitle: "Analyze Screenshot",
            systemImageName: "photo.on.rectangle.angled"
        )
        AppShortcut(
            intent: PeekSeedFromScreenshotIntent(),
            phrases: [
                "Peek seed from screenshot in \(.applicationName)",
                "Quick analyze screenshot in \(.applicationName)",
            ],
            shortTitle: "Peek Seed",
            systemImageName: "text.viewfinder"
        )
    }
}

extension Notification.Name {
    static let seedSeekerPendingScreenshot = Notification.Name("seedSeekerPendingScreenshot")
}
