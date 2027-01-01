// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import SeedSeekerKit

/// SwiftPM's debug executable and XCTest run without the packaging script.
/// Use the same checkout resources as ItemCatalog for these two hosts.
enum GameArtwork {
    static func url(_ name: String, _ ext: String) -> URL? {
        if let installed = Bundle.main.url(forResource: name, withExtension: ext) { return installed }
        #if DEBUG
        let assets = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("android/app/src/main/assets/third_party/shattered-pixel-dungeon")
        let url = assets.appendingPathComponent(name).appendingPathExtension(ext)
        if FileManager.default.fileExists(atPath: url.path) { return url }
        #endif
        return nil
    }

    @MainActor static let atlas: SpriteAtlas? = {
        if let bundled = SpriteAtlas.bundled { return bundled }
        guard let items = url("items", "png"), let icons = url("item_icons", "png") else { return nil }
        return SpriteAtlas(itemsURL: items, iconsURL: icons)
    }()
}
