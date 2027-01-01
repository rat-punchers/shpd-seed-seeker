// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Shortcuts to the last regular floor of each region. Exact limits, including
/// boss floor 20, remain available in the menu and Search settings.
enum FinderDepth {
    static let stops = FloorLimits.options.filter { $0 % 5 == 4 }

    static func options(in region: Int) -> [Int] {
        FloorLimits.options.filter { AnalyzeArt.regionIndex(for: $0) == region }
    }
}

struct FinderDepthPicker: View {
    @Binding var limit: Int
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        VStack(spacing: 8) {
            ViewThatFits(in: .horizontal) {
                HStack {
                    heading.fixedSize()
                    Spacer()
                    exactLimit.fixedSize()
                }
                VStack(alignment: .leading, spacing: 2) {
                    heading
                    exactLimit
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8),
                                     count: typeSize.isAccessibilitySize ? 3 : FinderDepth.stops.count),
                      spacing: 8) {
                ForEach(FinderDepth.stops, id: \.self, content: regionButton)
            }
        }
        .sensoryFeedback(.selection, trigger: limit)
    }

    private var heading: some View {
        Text("Maximum floor").font(.headline).accessibilityAddTraits(.isHeader)
    }

    private var exactLimit: some View {
        Menu {
            ForEach(FinderDepth.stops, id: \.self) { depth in
                Section(AnalyzeArt.regionName(for: depth)) {
                    ForEach(FinderDepth.options(in: AnalyzeArt.regionIndex(for: depth)), id: \.self) { floor in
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
                Text("\(AnalyzeArt.regionName(for: limit)) · \(limit)")
                Image(systemName: "chevron.up.chevron.down").font(.caption2.bold())
            }
            .font(.subheadline.weight(.semibold))
            .frame(minHeight: 44)
        }
        .accessibilityLabel("Choose maximum floor")
        .accessibilityValue("Floor \(limit), \(AnalyzeArt.regionName(for: limit))")
    }

    private func regionButton(_ depth: Int) -> some View {
        let region = AnalyzeArt.regionIndex(for: depth)
        let selected = depth == limit
        let shape = RoundedRectangle(cornerRadius: 15)
        return Button {
            withAnimation(AppTheme.glassSpring(reduceMotion)) { limit = depth }
        } label: {
            Text("\(depth)")
                .font(.system(.headline, design: .rounded, weight: .bold))
                .foregroundStyle(selected ? AppTheme.seed : .white)
                .shadow(color: .black, radius: 2)
                .padding(.vertical, 9)
                .frame(maxWidth: .infinity, minHeight: 85, alignment: .bottom)
                .background {
                    Image(decorative: "Depth\(region)")
                        .resizable().interpolation(.none)
                        .overlay {
                            LinearGradient(colors: [.clear, .black.opacity(0.6)],
                                           startPoint: .center, endPoint: .bottom)
                        }
                }
                .clipShape(shape)
                .overlay {
                    shape.strokeBorder(selected ? AppTheme.accent : Color.white.opacity(0.1),
                                       lineWidth: selected ? 2 : 1)
                }
                .overlay(alignment: .topTrailing) {
                    if selected {
                        Image(systemName: "checkmark.circle.fill")
                            .symbolRenderingMode(.palette)
                            .foregroundStyle(AppTheme.background, AppTheme.accent)
                            .font(.system(size: 17, weight: .bold))
                            .padding(6)
                    }
                }
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(AnalyzeArt.regionName(for: depth)), floor \(depth)")
        .accessibilityHint("Sets the maximum floor")
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
