import SeedSeekerKit
import SwiftUI

struct ScoutFloorFrames: PreferenceKey {
    static var defaultValue: [Int: CGRect] { [:] }
    static func reduce(value: inout [Int: CGRect], nextValue: () -> [Int: CGRect]) { value.merge(nextValue(), uniquingKeysWith: { _, next in next }) }
}
struct ScoutHeaderHeights: PreferenceKey {
    static var defaultValue: [Int: CGFloat] { [:] }
    static func reduce(value: inout [Int: CGFloat], nextValue: () -> [Int: CGFloat]) {
        value.merge(nextValue(), uniquingKeysWith: { _, next in next })
    }
}
struct ScoutOfferFrame: PreferenceKey {
    static var defaultValue: CGRect? { nil }
    static func reduce(value: inout CGRect?, nextValue: () -> CGRect?) { value = nextValue() ?? value }
}
struct ScoutViewportHeight: PreferenceKey {
    static var defaultValue: CGFloat { 0 }
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = nextValue() }
}

@Observable final class ScoutHeaderOffset {
    var value: CGFloat = 0
}

/// Geometry is cached without invalidating the document. Only the moving
/// header and the compact trinket tools observe scroll-dependent values.
final class ScoutScrollState {
    var floorFrames: [Int: CGRect] = [:]
    var headerHeights: [Int: CGFloat] = [:]
    var viewportHeight: CGFloat = 0
    var pendingAnchor: (seed: String, trinket: String?, depth: Int, offset: CGFloat)?
    private var headerOffsets: [Int: ScoutHeaderOffset] = [:]
    private var pinnedDepth: Int?

    func headerOffset(for depth: Int) -> ScoutHeaderOffset {
        if let offset = headerOffsets[depth] { return offset }
        let offset = ScoutHeaderOffset()
        headerOffsets[depth] = offset
        return offset
    }

    func updatePinnedHeader() {
        // Use the floor's layout position, never the translated header's
        // visual frame, so pinning cannot feed back into its own measurement.
        var frames: [Int: CGRect] = [:]
        for (depth, frame) in floorFrames {
            if let height = headerHeights[depth] {
                frames[depth] = CGRect(x: frame.minX, y: frame.minY, width: frame.width, height: height)
            }
        }
        let position = ScoutHeaderPosition.pinned(in: frames)
        if let previous = pinnedDepth, previous != position?.depth {
            headerOffset(for: previous).value = 0
        }
        pinnedDepth = position?.depth
        if let position, let frame = frames[position.depth] {
            let offset = headerOffset(for: position.depth)
            let translation = position.offset - frame.minY
            if offset.value != translation { offset.value = translation }
        }
    }
}

@Observable final class ScoutTrinketReveal {
    var fraction: Double = 0
}

struct ScoutTrinketTools: View {
    let model: ScoutViewModel
    let reveal: ScoutTrinketReveal
    let hasResult: Bool
    let onSelect: (String) -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack(alignment: .trailing) {
            Text(!hasResult ? "" : "J / K").font(.caption2).foregroundStyle(.tertiary).opacity(1 - reveal.fraction)
            HStack(spacing: 4) {
                ForEach(Array((model.world?.trinketOrder ?? []).prefix(4))) { item in
                    let applied = model.world?.selectedTrinket == item.id
                    Button { onSelect(item.id) } label: {
                        ItemSpriteView(item: item, pointSize: 20)
                            .frame(width: 28, height: 28)
                            .background(applied ? Color.shatteredMint.opacity(0.14) : Color.clear, in: RoundedRectangle(cornerRadius: 6))
                            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(applied ? Color.shatteredMint : Color.secondary.opacity(0.25), lineWidth: applied ? 2 : 1))
                    }
                    .buttonStyle(.plain).help(item.name)
                    .accessibilityLabel(item.name).accessibilityValue(applied ? "Selected" : "Not selected")
                    .disabled(model.loading || reveal.fraction == 0)
                }
            }
            .opacity(reveal.fraction).offset(y: reduceMotion ? 0 : (1 - reveal.fraction) * 28)
            .allowsHitTesting(reveal.fraction > 0).accessibilityHidden(reveal.fraction == 0)
        }.frame(width: 124, height: 28).clipped()
    }
}

struct ScoutFloorHeader: View {
    let depth: Int
    let world: ScoutWorld
    let mapOpen: Bool
    let onToggleMap: () -> Void

    var body: some View {
        if EngineInfo.shared.levelMapDepths.contains(depth) {
            Button(action: onToggleMap) { content }
                .buttonStyle(.plain)
                .help(mapOpen ? "Hide floor map" : "Show floor map")
                .accessibilityValue(mapOpen ? "Map expanded" : "Map collapsed")
        } else { content }
    }

    private var content: some View {
        HStack {
            if EngineInfo.shared.levelMapDepths.contains(depth) {
                Image(systemName: mapOpen ? "chevron.down" : "chevron.right")
                    .font(.caption.bold()).foregroundStyle(.secondary)
                    .frame(width: 10)
            }
            Text("Floor \(depth)").font(.headline)
            if let feeling = world.feelings[depth] { FloorFeelingSpriteView(feeling: feeling) }
            Text(Region.at(depth).rawValue).foregroundStyle(.secondary)
            if let quest = world.quests.first(where: { $0.depth == depth }) {
                Text("· \(quest.variant.label)").foregroundStyle(.tertiary)
            }
            if world.isFarmingFloor(depth) {
                Text("· Garden").foregroundStyle(Color.seedAccent)
                    .help("Dark floor with a garden.")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal).padding(.vertical, 9)
        .background(Color.inspector)
        .contentShape(Rectangle())
    }

}

/// Move the real header inside its floor. Offset affects drawing, not the
/// document's layout, and keeps a single accessible header for each floor.
struct ScoutMovingHeader: View {
    let depth: Int
    let state: ScoutHeaderOffset
    let world: ScoutWorld
    let mapOpen: Bool
    let onToggleMap: () -> Void

    var body: some View {
        ScoutFloorHeader(depth: depth, world: world, mapOpen: mapOpen, onToggleMap: onToggleMap)
            .offset(y: state.value)
    }
}
