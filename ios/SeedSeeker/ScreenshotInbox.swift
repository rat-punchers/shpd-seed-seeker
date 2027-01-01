// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import UIKit

/// Pending screenshot or seed handoff from App Intents, Share Extension, or Open In.
enum ScreenshotInbox {
    static let appGroupID = "group.dev.seedseeker.ios"
    static let pendingName = "pending-screenshot.png"
    static let autoAnalyzeFlagName = "pending-screenshot-auto.flag"
    static let pendingSeedName = "pending-seed.txt"
    static let analyzeURL = URL(string: "seedseeker://analyze-screenshot")!

    /// Preserve the original, parameterless URL for sideloads. A source
    /// explicitly naming the shared container must never read the clipboard.
    static func allowsPasteboard(from url: URL) -> Bool {
        guard url.scheme?.lowercased() == analyzeURL.scheme,
              url.host?.lowercased() == analyzeURL.host else { return false }
        return url.query == nil
    }

    struct PendingScreenshot {
        let image: UIImage
        let autoAnalyzeSingle: Bool
    }

    static var directory: URL {
        if let group = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroupID) {
            return group
        }
        let support = URL.applicationSupportDirectory.appendingPathComponent("SeedSeeker/Inbox", isDirectory: true)
        try? FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        return support
    }

    static var pendingURL: URL { directory.appendingPathComponent(pendingName) }
    private static var autoFlagURL: URL { directory.appendingPathComponent(autoAnalyzeFlagName) }
    private static var pendingSeedURL: URL { directory.appendingPathComponent(pendingSeedName) }

    static func save(imageData: Data, autoAnalyzeSingle: Bool = false) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try imageData.write(to: pendingURL, options: .atomic)
        if autoAnalyzeSingle {
            try Data("1".utf8).write(to: autoFlagURL, options: .atomic)
        } else {
            try? FileManager.default.removeItem(at: autoFlagURL)
        }
    }

    static func save(image: UIImage, autoAnalyzeSingle: Bool = false) throws {
        guard let data = image.pngData() ?? image.jpegData(compressionQuality: 0.95) else {
            throw CocoaError(.fileWriteUnknown)
        }
        try save(imageData: data, autoAnalyzeSingle: autoAnalyzeSingle)
    }

    static func savePendingSeed(_ code: String) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try Data(code.utf8).write(to: pendingSeedURL, options: .atomic)
    }

    /// Consumes a pending screenshot with its auto-analyze preference if present.
    static func takePendingScreenshot() -> PendingScreenshot? {
        let url = pendingURL
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        let autoAnalyze = FileManager.default.fileExists(atPath: autoFlagURL.path)
        defer {
            try? FileManager.default.removeItem(at: url)
            try? FileManager.default.removeItem(at: autoFlagURL)
        }
        guard let data = try? Data(contentsOf: url), let image = UIImage(data: data) else { return nil }
        return PendingScreenshot(image: image, autoAnalyzeSingle: autoAnalyze)
    }

    /// Consumes a pending screenshot image if present.
    static func takeImage() -> UIImage? {
        takePendingScreenshot()?.image
    }

    /// Consumes a pending seed code handed off by a Shortcut if present.
    static func takePendingSeed() -> String? {
        let url = pendingSeedURL
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        defer { try? FileManager.default.removeItem(at: url) }
        guard let data = try? Data(contentsOf: url) else { return nil }
        let trimmed = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }
}
