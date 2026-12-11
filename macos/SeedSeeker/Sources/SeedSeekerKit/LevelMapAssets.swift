// SPDX-License-Identifier: GPL-3.0-or-later
import CSeedFinder
import CoreGraphics
import Foundation
import ImageIO

/// Cached decoded PNG sheets served directly from Rust's embedded level-map
/// asset allowlist (`seedfinder_level_map_asset`), avoiding duplicate bundles.
@MainActor public final class LevelMapAssetStore {
    public static let shared = LevelMapAssetStore()

    private var sheets: [String: CGImage] = [:]
    private var crops: [CropKey: CGImage] = [:]

    private struct CropKey: Hashable {
        let assetID: String
        let x: Int
        let y: Int
        let width: Int
        let height: Int
    }

    /// Loads and caches an embedded PNG sheet by its allowlisted asset ID
    /// (for example `"ghost.png"`, `"terrain_features.png"`, `"tiles_sewers.png"`).
    public func sheet(named id: String) -> CGImage? {
        if let cached = sheets[id] { return cached }
        let utf8 = Data(id.utf8)
        guard let data = try? enginePacket({ out, length in
            utf8.withUnsafeBytes { bytes in
                seedfinder_level_map_asset(
                    bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count, out, length
                )
            }
        }),
            let source = CGImageSourceCreateWithData(data as CFData, nil),
            let image = CGImageSourceCreateImageAtIndex(source, 0, nil)
        else { return nil }
        sheets[id] = image
        return image
    }

    /// Crops and caches a sub-rectangle from an embedded PNG sheet.
    public func crop(assetID: String, x: Int, y: Int, width: Int, height: Int) -> CGImage? {
        let key = CropKey(assetID: assetID, x: x, y: y, width: width, height: height)
        if let cached = crops[key] { return cached }
        guard let sheet = sheet(named: assetID),
              x >= 0, y >= 0, width > 0, height > 0,
              x + width <= sheet.width, y + height <= sheet.height,
              let cropped = sheet.cropping(to: CGRect(x: x, y: y, width: width, height: height))
        else { return nil }
        crops[key] = cropped
        return cropped
    }
}
