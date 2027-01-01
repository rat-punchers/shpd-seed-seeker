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
struct ScoutViewportHeight: PreferenceKey {
    static var defaultValue: CGFloat { 0 }
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = nextValue() }
}

@Observable final class ScoutHeaderOffset {
    var value: CGFloat = 0
}

/// The moving header observes the offset without invalidating the document.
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

struct ScoutMovingHeader: View {
    let floor: ScoutInventory.Floor
    let state: ScoutHeaderOffset
    let mapOpen: Bool
    let onToggleMap: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            if floor.mapAvailable {
                Button(action: onToggleMap) {
                    HStack(spacing: 6) {
                        Image(systemName: mapOpen ? "chevron.down" : "chevron.right").font(.caption).frame(width: 10)
                        title
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(mapOpen ? "Hide floor map" : "Show floor map")
                .accessibilityValue(mapOpen ? "Map expanded" : "Map collapsed")
                Button(mapOpen ? "Hide map" : "Map", systemImage: "map", action: onToggleMap)
                    .buttonStyle(.borderless).controlSize(.small)
                    .accessibilityLabel("\(mapOpen ? "Hide" : "Show") map for \(floor.title)")
            } else {
                title
                Spacer()
            }
        }
        .padding(.horizontal, 11).padding(.vertical, 6)
        .background(Color.primary.opacity(0.045)).background(Color.workspace)
        .overlay(alignment: .bottom) { Divider() }
        .offset(y: state.value)
    }

    private var title: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 8) {
                Text(floor.title).fontWeight(.medium).monospacedDigit()
                Text(floor.subtitle).font(.callout).foregroundStyle(.secondary)
            }
            if let quest = floor.quest {
                Text("\(quest.kind.giverLabel) · \(quest.variant.label)")
                    .font(.callout).foregroundStyle(Color.seedAccent)
            }
        }.accessibilityAddTraits(.isHeader)
    }
}
