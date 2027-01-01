// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Shortcuts to the last regular floor of each region. Exact limits, including
/// boss floor 20, remain available in the menu and Search settings.
enum FinderDepth {
    static let stops = FloorLimits.options.filter { $0 % 5 == 4 }

    static func options(in region: Int) -> [Int] {
        FloorLimits.options.filter { DungeonRegion.regionIndex(for: $0) == region }
    }
}

struct FinderDepthPicker: View {
    @Binding var limit: Int
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ViewThatFits(in: .horizontal) {
                HStack { heading.fixedSize(); Spacer(); exactLimit.fixedSize() }
                VStack(alignment: .leading, spacing: 0) { heading; exactLimit }
            }
            Slider(value: Binding(
                get: { Double(FloorLimits.index(of: limit)) },
                set: { limit = FloorLimits.options[Int($0.rounded())] }
            ), in: 0...Double(FloorLimits.options.count - 1), step: 1,
                   label: { Text("Maximum floor") }, tick: { SliderTick($0) })
                .accessibilityValue("Floor \(limit), \(DungeonRegion.regionName(for: limit))")
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 6),
                                     count: typeSize.isAccessibilitySize ? 3 : FinderDepth.stops.count),
                      spacing: 6) {
                ForEach(FinderDepth.stops, id: \.self, content: regionButton)
            }
        }
        .sensoryFeedback(.selection, trigger: limit)
    }

    private var heading: some View {
        Text("Floor limit").font(.body.weight(.medium)).accessibilityAddTraits(.isHeader)
    }

    private var exactLimit: some View {
        Menu {
            ForEach(FinderDepth.stops, id: \.self) { depth in
                Section(DungeonRegion.regionName(for: depth)) {
                    ForEach(FinderDepth.options(in: DungeonRegion.regionIndex(for: depth)), id: \.self) { floor in
                        Button {
                            limit = floor
                        } label: {
                            if limit == floor {
                                Label("Floor \(floor)", systemImage: "checkmark")
                            } else {
                                Text("Floor \(floor)")
                            }
                        }
                    }
                }
            }
        } label: {
            HStack(spacing: 6) {
                Text("\(DungeonRegion.regionName(for: limit)) · \(limit)")
                Image(systemName: "chevron.up.chevron.down").font(.caption2.bold())
            }
            .font(.subheadline.weight(.semibold))
            .frame(minHeight: 44)
        }
        .accessibilityLabel("Choose maximum floor")
        .accessibilityValue("Floor \(limit), \(DungeonRegion.regionName(for: limit))")
    }

    private func regionButton(_ depth: Int) -> some View {
        let selected = depth == limit
        return Button {
            withAnimation(AppTheme.glassSpring(reduceMotion)) { limit = depth }
        } label: {
            Text("\(depth)")
                .font(.subheadline.monospacedDigit().weight(.semibold))
                .foregroundStyle(selected ? AppTheme.onAccent : AppTheme.accent)
                .frame(maxWidth: .infinity, minHeight: 34)
                .background(selected ? AppTheme.accent : AppTheme.accent.opacity(0.08), in: .capsule)
                .frame(minHeight: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(DungeonRegion.regionName(for: depth)), floor \(depth)")
        .accessibilityHint("Sets the maximum floor")
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
