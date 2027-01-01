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

/// The same region boundaries drive the limit picker, report, and maps.
enum DungeonRegion {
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

}
