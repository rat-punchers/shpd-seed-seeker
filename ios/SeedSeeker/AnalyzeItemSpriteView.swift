// SPDX-License-Identifier: GPL-3.0-or-later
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

/// Idle sprite film sourced from Rust's embedded `seedfinder_level_map_asset`
/// PNG sheets, matching `web-v2/src/features/analyze/report/art.ts`.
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

    static let gooBoss = SpriteFilmSpec(
        assetID: "goo.png", sheetWidth: 256, cellWidth: 20, cellHeight: 14, frames: [2, 1, 0, 0, 1], fps: 10
    )

    /// Region-specific alchemy pot tile from `terrain_features.png` (`135 + 16 * region`).
    @MainActor
    static func alchemyPotImage(depth: Int) -> CGImage? {
        let region = min(4, max(0, (depth - 1) / 5))
        let cell = 135 + 16 * region
        return LevelMapAssetStore.shared.crop(
            assetID: "terrain_features.png",
            x: (cell % 16) * 16, y: (cell / 16) * 16, width: 16, height: 16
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

    static func regionTileset(for depth: Int) -> String {
        switch regionIndex(for: depth) {
        case 0: "tiles_sewers.png"
        case 1: "tiles_prison.png"
        case 2: "tiles_caves.png"
        case 3: "tiles_city.png"
        default: "tiles_halls.png"
        }
    }
}

/// Animated pixel-art sprite backed by `LevelMapAssetStore`, holding frame 0
/// when Reduce Motion is enabled.
struct AnalyzeFilmSprite: View {
    let spec: SpriteFilmSpec
    var scale: CGFloat = 2
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let width = CGFloat(spec.cellWidth) * scale
        let height = CGFloat(spec.cellHeight) * scale
        Group {
            if reduceMotion || spec.frames.count <= 1 {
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
        if let cg = LevelMapAssetStore.shared.crop(
            assetID: spec.assetID, x: rect.x, y: rect.y, width: rect.w, height: rect.h
        ) {
            Image(decorative: cg, scale: 1)
                .interpolation(.none)
                .resizable()
                .scaledToFit()
        }
    }
}
