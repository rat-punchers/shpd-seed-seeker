// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import UIKit

/// Pending screenshot handoff from App Intents, Share Extension, or Open In.
enum ScreenshotInbox {
    static let appGroupID = "group.dev.seedseeker.ios"
    static let pendingName = "pending-screenshot.png"
    static let analyzeURL = URL(string: "seedseeker://analyze-screenshot")!

    static var directory: URL {
        if let group = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroupID) {
            return group
        }
        let support = URL.applicationSupportDirectory.appendingPathComponent("SeedSeeker/Inbox", isDirectory: true)
        try? FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        return support
    }

    static var pendingURL: URL { directory.appendingPathComponent(pendingName) }

    static func save(imageData: Data) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try imageData.write(to: pendingURL, options: .atomic)
    }

    static func save(image: UIImage) throws {
        guard let data = image.pngData() ?? image.jpegData(compressionQuality: 0.95) else {
            throw CocoaError(.fileWriteUnknown)
        }
        try save(imageData: data)
    }

    /// Consumes a pending screenshot if present.
    static func takeImage() -> UIImage? {
        let url = pendingURL
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        defer { try? FileManager.default.removeItem(at: url) }
        guard let data = try? Data(contentsOf: url) else { return nil }
        return UIImage(data: data)
    }
}
