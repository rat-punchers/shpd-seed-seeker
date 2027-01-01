import SeedSeekerKit
import SwiftUI

/// An item's real Shattered Pixel Dungeon sprite, pulsing with its
/// enchantment/curse glow when it carries one.
///
/// `SpriteAtlas` crops the art to its alpha bounding box, centres it and draws a
/// ring's type glyph, all nearest-neighbour at 2× so it stays crisp on Retina.
/// The glow is a solid colour layer masked to the sprite's opaque pixels whose
/// opacity fades linearly 0 → 0.6 → 0 over `2 × period` seconds — the same
/// reproduction of upstream's `texel*(1-v) + glow*v` shader the web app uses, so
/// only the silhouette tints and there is no halo outside it.
///
/// Falls back to a question mark if the item or its atlas is missing.
struct ItemSpriteView: View {
    /// The concrete item, or nil when it is unavailable.
    var item: CatalogItem?
    /// The ring gems of the run this item belongs to, when it belongs to one:
    /// a ring is drawn in its run's gem cell, so a scouted item must pass its
    /// world's table. Nil keeps the catalog's own cell, which is what a
    /// seedless surface — the requirement board — has to draw.
    var ringGems: RingGems?
    /// Enchantment or curse glow to pulse with, if any.
    var glow: ItemGlow?
    /// Box edge in points. Multiples of 8 keep the pixel scale integral.
    var pointSize: Int = 32
    /// Accessibility label; the sprite is decorative when nil.
    var label: String?

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            artwork
            if let glow {
                SpriteGlowLayer(glow: glow, reduceMotion: reduceMotion) { artwork }
                    // Restart the pulse from zero whenever the effect changes,
                    // since list rows are reused as the manifest re-renders.
                    .id(glow)
            }
            // Stacked above the glow: the glyph is the only thing distinguishing
            // one ring from another, so it must stay solid rather than pulse
            // with a curse. The web draws it as a sibling after the glow too.
            typeIcon
        }
        .frame(width: CGFloat(pointSize), height: CGFloat(pointSize))
        .accessibilityHidden(label == nil)
        .accessibilityLabel(label ?? "")
    }

    /// The item art alone — also the glow's mask, hence excluding the glyph.
    @ViewBuilder private var artwork: some View {
        if let image = sprite(.art) {
            pixels(image)
        } else {
            Image(systemName: "questionmark")
                .font(.system(size: CGFloat(pointSize) * 0.6, weight: .medium))
                .foregroundStyle(Color.seedAccent)
        }
    }

    /// A ring's type glyph, in the same box so it lands where it does in
    /// ``SpriteLayer/whole``. Empty for every other item.
    @ViewBuilder private var typeIcon: some View {
        if let image = sprite(.typeIcon) { pixels(image) }
    }

    private func pixels(_ image: CGImage) -> some View {
        Image(decorative: image, scale: CGFloat(SpriteAtlas.pixelScale))
            .interpolation(.none)
            .antialiased(false)
    }

    private func sprite(_ layer: SpriteLayer) -> CGImage? {
        guard let item else { return nil }
        return GameArtwork.atlas?.composedSprite(spriteIndex: item.spriteIndex(in: ringGems),
                                                   typeIcon: item.typeIconIndex,
                                                   pointSize: pointSize, layer: layer)
    }
}

/// The pulsing glow overlay: `mask`'s opaque pixels tinted with the glow colour,
/// its opacity animating linearly between 0 and ``ItemGlow/peakOpacity``. Held
/// at a static blend instead when the system asks for reduced motion, matching
/// the web app under `prefers-reduced-motion`.
struct SpriteGlowLayer<Mask: View>: View {
    let glow: ItemGlow
    let reduceMotion: Bool
    @ViewBuilder let mask: Mask
    @State private var atPeak = false

    var body: some View {
        let (red, green, blue) = glow.components
        return Color(.sRGB, red: red, green: green, blue: blue, opacity: 1)
            .mask { mask }
            .opacity(reduceMotion ? ItemGlow.reducedMotionOpacity
                                  : (atPeak ? ItemGlow.peakOpacity : 0))
            .allowsHitTesting(false)
            .onAppear {
                guard !reduceMotion else { return }
                // One `period` in, one back out: a full cycle is 2 × period.
                withAnimation(.linear(duration: glow.period).repeatForever(autoreverses: true)) {
                    atPeak = true
                }
            }
    }
}

/// Seeded map artwork shares the item-list pulse while keeping identity glyphs solid.
struct MapItemSpriteView: View {
    let item: LevelMapDocument.TooltipItem
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            pixels(.art)
            if let glow = item.glow, glow.color.count == 3 {
                let color = String(format: "#%02x%02x%02x", Int(glow.color[0]), Int(glow.color[1]), Int(glow.color[2]))
                SpriteGlowLayer(glow: ItemGlow(hex: color, period: glow.periodMs / 1000), reduceMotion: reduceMotion) { pixels(.art) }.id(glow)
            }
            pixels(.typeIcon)
        }
        .offset(x: -CGFloat(16 - (GameArtwork.atlas?.bounds(forSprite: item.image).width ?? 16)))
        .frame(width: 32, height: 32).accessibilityHidden(true)
    }

    @ViewBuilder private func pixels(_ layer: SpriteLayer) -> some View {
        if let image = GameArtwork.atlas?.inspectionSprite(spriteIndex: item.image, icon: item.icon, pointSize: 32, layer: layer) {
            Image(decorative: image, scale: CGFloat(SpriteAtlas.pixelScale)).interpolation(.none).antialiased(false)
        }
    }
}
