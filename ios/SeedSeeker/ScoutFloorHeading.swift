// SPDX-License-Identifier: GPL-3.0-or-later
import ImageIO
import Observation
import SeedSeekerKit
import SwiftUI
import UIKit

struct ScoutBadge: View {
    let text: String
    var color: Color = .secondary
    var weight: Font.Weight = .medium
    var body: some View {
        Text(text).font(.caption2.weight(weight)).foregroundStyle(color)
            .padding(.horizontal, 7).padding(.vertical, 4)
            .background(color.opacity(0.12), in: RoundedRectangle(cornerRadius: 6))
            .lineLimit(1).minimumScaleFactor(0.7)
    }
}

struct ScoutFloorHeading: View {
    let depth: Int
    let world: ScoutWorld
    var mapExpanded = false
    var onMapToggle: (() -> Void)?
    var onCloseMap: (() -> Void)?
    var body: some View {
        Group {
            if let onMapToggle {
                Button(action: onMapToggle) { content }
                    .buttonStyle(.plain)
                    .accessibilityLabel("\(mapExpanded ? "Hide" : "Show") floor \(depth) map")
                    .accessibilityValue(mapExpanded ? "Map expanded" : "Map collapsed")
            } else { content }
        }.frame(minHeight: 48)
    }
    var content: some View {
        HStack(spacing: 6) {
            FloorTitle(title: "Floor \(depth)", depth: depth, feeling: world.feelings[depth])
            if let quest = world.quests.first(where: { $0.depth == depth }) {
                Text(quest.variant.label).font(.caption.weight(.medium))
                    .foregroundStyle(AppTheme.accent)
            }
            Spacer(minLength: 0)
            if world.isFarmingFloor(depth) { ScoutBadge(text: "Garden", color: AppTheme.accent) }
            let count = world.items.filter { $0.depth == depth }.count
            Text(count == 1 ? "1 item" : "\(count) items").font(.caption2).foregroundStyle(.secondary).fixedSize()
            if let onCloseMap {
                Button("Close map", systemImage: "xmark", action: onCloseMap)
                    .labelStyle(.iconOnly)
                    .font(.subheadline.weight(.semibold))
                    .buttonStyle(.glass)
                    .buttonBorderShape(.circle)
            } else if onMapToggle != nil {
                Image(systemName: "chevron.right")
                    .font(.caption).foregroundStyle(.secondary)
                    .rotationEffect(.degrees(mapExpanded ? 90 : 0))
            }
        }
        .padding(.vertical, 6)
        .contentShape(Rectangle())
    }
}

/// Hides the part of the seed input scrolled above the header. Only the top
/// edge ever needs cutting, so the other sides leave room for interactive
/// glass to stretch when pressed.
struct CollapseClip: Shape {
    var clipsTop: Bool

    func path(in rect: CGRect) -> Path {
        let slack: CGFloat = 32
        return Path(CGRect(x: rect.minX - slack, y: clipsTop ? rect.minY : rect.minY - slack,
                           width: rect.width + slack * 2,
                           height: rect.height + (clipsTop ? slack : slack * 2)))
    }
}
