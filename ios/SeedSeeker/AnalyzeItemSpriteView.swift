// SPDX-License-Identifier: GPL-3.0-or-later
import ImageIO
import SeedSeekerKit
import SwiftUI

/// Renders any seed report item sprite: catalog equipment uses `ItemSpriteView`
/// (with seeded `RingGems`, ring glyph, and enchantment/curse glow), while
/// consumables and other items use cached `SpriteAtlas.inspectionSprite`.
struct AnalyzeItemSpriteView: View {
    let item: SeedReportDocument.Item
    let ringGems: RingGems?
    var pointSize: Int = 28

    private var glow: ItemGlow? {
        guard item.category != "wand" else { return nil }
        if let effect = item.effect {
            return effect.kind == "curse" ? curseGlow : effectGlow(effect.name)
        }
        return item.cursed ? curseGlow : nil
    }

    var body: some View {
        if let catalog = ItemCatalog.findById(item.id) {
            ItemSpriteView(item: catalog, ringGems: ringGems, glow: glow, pointSize: pointSize)
        } else {
            ReportSpriteView(spriteIndex: item.spriteIndex, icon: item.icon, pointSize: pointSize)
        }
    }
}

/// Renders a raw atlas cell + optional icon glyph rectangle from `SpriteAtlas`.
struct ReportSpriteView: View {
    let spriteIndex: Int
    let icon: [Int]?
    var pointSize: Int = 24

    var body: some View {
        Group {
            if let image = SpriteAtlas.bundled?.inspectionSprite(
                spriteIndex: spriteIndex, icon: icon, pointSize: pointSize, layer: .whole
            ) {
                Image(decorative: image, scale: CGFloat(SpriteAtlas.pixelScale))
                    .interpolation(.none)
                    .antialiased(false)
            } else {
                Image(systemName: "square.dashed")
                    .font(.system(size: CGFloat(pointSize) * 0.6))
                    .foregroundStyle(.secondary)
            }
        }
        .frame(width: CGFloat(pointSize), height: CGFloat(pointSize))
        .accessibilityHidden(true)
    }
}

/// Cached decoded PNGs bundled in `Bundle.main` (bosses, alchemy pots, dungeon icons).
@MainActor final class AnalyzeBundleAssets {
    static let shared = AnalyzeBundleAssets()
    private var sheets: [String: CGImage] = [:]
    private var crops: [CropKey: CGImage] = [:]

    private struct CropKey: Hashable {
        let name: String
        let x: Int
        let y: Int
        let width: Int
        let height: Int
    }

    func sheet(named fileName: String) -> CGImage? {
        if let cached = sheets[fileName] { return cached }
        let stem = (fileName as NSString).deletingPathExtension
        let ext = (fileName as NSString).pathExtension
        guard let url = Bundle.main.url(forResource: stem, withExtension: ext.isEmpty ? "png" : ext),
              let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil)
        else { return nil }
        sheets[fileName] = image
        return image
    }

    func crop(fileName: String, x: Int, y: Int, width: Int, height: Int) -> CGImage? {
        let key = CropKey(name: fileName, x: x, y: y, width: width, height: height)
        if let cached = crops[key] { return cached }
        guard let sheet = sheet(named: fileName),
              x >= 0, y >= 0, width > 0, height > 0,
              x + width <= sheet.width, y + height <= sheet.height,
              let cropped = sheet.cropping(to: CGRect(x: x, y: y, width: width, height: height))
        else { return nil }
        crops[key] = cropped
        return cropped
    }
}

/// Crops SHPD interface icons from bundled `dungeon-icons.png`, matching
/// `web-v2/src/shared/ui/game-icons.ts`.
struct AnalyzeDungeonIcon: View {
    enum Kind {
        case catalog
        case challengeOff
        case challengeOn
        case stairs
        case feeling(FloorFeeling)

        var rect: (x: Int, y: Int, w: Int, h: Int) {
            switch self {
            case .catalog: (80, 48, 13, 16)
            case .challengeOff: (144, 16, 15, 12)
            case .challengeOn: (144, 32, 15, 12)
            case .stairs: (0, 64, 15, 16)
            case .feeling(let feeling): (16 * feeling.rawValue, 64, 15, 16)
            }
        }
    }

    let kind: Kind
    var pointSize: CGFloat = 22

    var body: some View {
        let r = kind.rect
        Group {
            if let cg = AnalyzeBundleAssets.shared.crop(
                fileName: "dungeon-icons.png", x: r.x, y: r.y, width: r.w, height: r.h
            ) {
                Image(decorative: cg, scale: 1)
                    .interpolation(.none)
                    .resizable()
                    .scaledToFit()
            }
        }
        .frame(width: pointSize, height: pointSize)
        .accessibilityHidden(true)
    }
}

/// Idle sprite film sourced from `LevelMapAssetStore` (Rust-embedded PNGs) or
/// `AnalyzeBundleAssets` (bundled PNGs), matching `web-v2/src/features/analyze/report/art.ts`.
struct SpriteFilmSpec {
    let assetID: String
    let sheetWidth: Int
    let cellWidth: Int
    let cellHeight: Int
    let frames: [Int]
    let fps: Double

    var frameDuration: Double { 1.0 / max(1.0, fps) }

    func frameRect(at index: Int) -> (x: Int, y: Int, w: Int, h: Int) {
        let columns = max(1, sheetWidth / cellWidth)
        let frame = frames[index % frames.count]
        return ((frame % columns) * cellWidth, (frame / columns) * cellHeight, cellWidth, cellHeight)
    }
}

enum AnalyzeArt {
    static let bossFilms: [Int: SpriteFilmSpec] = [
        5: SpriteFilmSpec(assetID: "goo.png", sheetWidth: 256, cellWidth: 20, cellHeight: 14, frames: [2, 1, 0, 0, 1], fps: 10),
        10: SpriteFilmSpec(assetID: "tengu.png", sheetWidth: 256, cellWidth: 14, cellHeight: 16, frames: [0, 0, 0, 1], fps: 2),
        15: SpriteFilmSpec(assetID: "dm300.png", sheetWidth: 256, cellWidth: 25, cellHeight: 22, frames: [0, 1], fps: 10),
        20: SpriteFilmSpec(assetID: "king.png", sheetWidth: 256, cellWidth: 16, cellHeight: 16, frames: Array(repeating: 0, count: 12) + [1, 2], fps: 12),
        25: SpriteFilmSpec(assetID: "yog.png", sheetWidth: 256, cellWidth: 20, cellHeight: 19, frames: [0, 1, 2, 2, 1, 0, 3, 4, 4, 3, 0, 5, 6, 6, 5], fps: 10),
    ]

    static let questNPCs: [String: SpriteFilmSpec] = [
        "ghost": SpriteFilmSpec(assetID: "ghost.png", sheetWidth: 128, cellWidth: 14, cellHeight: 15, frames: [0, 1], fps: 5),
        "wandmaker": SpriteFilmSpec(
            assetID: "wandmaker.png", sheetWidth: 64, cellWidth: 12, cellHeight: 14,
            frames: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 3, 3, 3, 3, 3, 2, 1], fps: 10
        ),
        "blacksmith": SpriteFilmSpec(
            assetID: "blacksmith.png", sheetWidth: 64, cellWidth: 13, cellHeight: 16,
            frames: [0, 0, 0, 0, 0, 0, 0, 1, 2, 2, 2, 3], fps: 15
        ),
        "imp": SpriteFilmSpec(
            assetID: "imp.png", sheetWidth: 64, cellWidth: 12, cellHeight: 14,
            frames: [0, 1, 2, 3, 0, 1, 2, 3, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 1, 2, 3], fps: 10
        ),
    ]

    static let ghostTargets: [String: SpriteFilmSpec] = [
        "fetid_rat": SpriteFilmSpec(assetID: "rat.png", sheetWidth: 256, cellWidth: 16, cellHeight: 15, frames: [32, 32, 32, 33], fps: 2),
        "gnoll_trickster": SpriteFilmSpec(assetID: "gnoll.png", sheetWidth: 256, cellWidth: 12, cellHeight: 15, frames: [42, 42, 42, 43, 42, 42, 43, 43], fps: 2),
        "great_crab": SpriteFilmSpec(assetID: "crab.png", sheetWidth: 256, cellWidth: 16, cellHeight: 16, frames: [32, 33, 32, 34], fps: 5),
    ]

    static let blacksmithTargets: [String: SpriteFilmSpec] = [
        "gnoll": SpriteFilmSpec(assetID: "gnoll_geomancer.png", sheetWidth: 256, cellWidth: 12, cellHeight: 16, frames: [21, 21, 21, 22, 21, 21, 22, 22], fps: 1),
        "crystal": SpriteFilmSpec(assetID: "crystal_guardian.png", sheetWidth: 256, cellWidth: 12, cellHeight: 15, frames: [0, 0, 0, 1], fps: 2),
    ]

    static let wandmakerItems: [String: Int] = [
        "corpse_dust": 465,
        "elemental_embers": 467,
        "rotberry": 384,
    ]

    static let impStatueSpriteIndex = 474

    /// Full 16×20 raised region alchemy pot from bundled `alchemy_pots.png`
    /// (`packages/design/public/textures/alchemy_pots.png`), matching web-v2.
    @MainActor
    static func alchemyPotImage(depth: Int) -> CGImage? {
        let region = regionIndex(for: depth)
        return AnalyzeBundleAssets.shared.crop(
            fileName: "alchemy_pots.png",
            x: region * 16, y: 0, width: 16, height: 20
        )
    }

    static func regionIndex(for depth: Int) -> Int {
        min(4, max(0, (depth - 1) / 5))
    }

    static func regionName(for depth: Int) -> String {
        switch regionIndex(for: depth) {
        case 0: "Sewers"
        case 1: "Prison"
        case 2: "Caves"
        case 3: "Dwarven City"
        default: "Demon Halls"
        }
    }

    static func regionColor(for depth: Int) -> Color {
        switch regionIndex(for: depth) {
        case 0: Color(red: 86/255, green: 168/255, blue: 118/255)
        case 1: Color(red: 110/255, green: 142/255, blue: 186/255)
        case 2: Color(red: 184/255, green: 136/255, blue: 86/255)
        case 3: Color(red: 186/255, green: 158/255, blue: 88/255)
        default: Color(red: 192/255, green: 92/255, blue: 92/255)
        }
    }
}

/// Animated pixel-art sprite backed by `LevelMapAssetStore` or `AnalyzeBundleAssets`,
/// holding frame 0 when Reduce Motion is enabled or `animated` is false.
struct AnalyzeFilmSprite: View {
    let spec: SpriteFilmSpec
    var scale: CGFloat = 2
    var animated: Bool = true
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let width = CGFloat(spec.cellWidth) * scale
        let height = CGFloat(spec.cellHeight) * scale
        Group {
            if !animated || reduceMotion || spec.frames.count <= 1 {
                frameImage(0)
            } else {
                TimelineView(.periodic(from: .now, by: spec.frameDuration)) { timeline in
                    let tick = Int(timeline.date.timeIntervalSinceReferenceDate / spec.frameDuration)
                    frameImage(abs(tick) % spec.frames.count)
                }
            }
        }
        .frame(width: width, height: height)
        .accessibilityHidden(true)
    }

    @ViewBuilder
    private func frameImage(_ index: Int) -> some View {
        let rect = spec.frameRect(at: index)
        let cg = LevelMapAssetStore.shared.crop(
            assetID: spec.assetID, x: rect.x, y: rect.y, width: rect.w, height: rect.h
        ) ?? AnalyzeBundleAssets.shared.crop(
            fileName: spec.assetID, x: rect.x, y: rect.y, width: rect.w, height: rect.h
        )
        if let cg {
            Image(decorative: cg, scale: 1)
                .interpolation(.none)
                .resizable()
                .scaledToFit()
        }
    }
}
