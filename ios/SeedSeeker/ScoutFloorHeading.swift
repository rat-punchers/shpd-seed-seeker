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
    var region: String {
        switch depth {
        case ..<6: "Sewers"
        case ..<11: "Prison"
        case ..<16: "Caves"
        case ..<21: "Dwarven City"
        default: "Demon Halls"
        }
    }
    var regionRGB: (red: Double, green: Double, blue: Double) {
        switch depth {
        case ..<6: (127, 226, 184)
        case ..<11: (143, 183, 232)
        case ..<16: (216, 162, 107)
        case ..<21: (201, 166, 232)
        default: (232, 143, 143)
        }
    }
    var color: Color {
        Color(red: regionRGB.red / 255, green: regionRGB.green / 255, blue: regionRGB.blue / 255)
    }
    var questColor: Color {
        Color(red: (regionRGB.red * 0.84 + 234 * 0.16) / 255,
              green: (regionRGB.green * 0.84 + 234 * 0.16) / 255,
              blue: (regionRGB.blue * 0.84 + 234 * 0.16) / 255)
    }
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
            RoundedRectangle(cornerRadius: 2).fill(color).frame(width: 3, height: 16)
            Text("FLOOR \(depth)").font(.caption.weight(.bold)).tracking(0.25).fixedSize()
            if let feeling = world.feelings[depth] { FloorFeelingSpriteView(feeling: feeling).fixedSize() }
            Text(region).font(.caption).foregroundStyle(color.opacity(0.9))
                .lineLimit(1).minimumScaleFactor(0.85)
            if let quest = world.quests.first(where: { $0.depth == depth }) {
                Text(quest.variant.label).font(.caption2.weight(.semibold))
                    .foregroundStyle(questColor)
                    .lineLimit(1).minimumScaleFactor(0.8)
                    .padding(.horizontal, 8).padding(.vertical, 3)
                    .background(color.opacity(0.11), in: Capsule())
                    .overlay(Capsule().strokeBorder(color.opacity(0.3), lineWidth: 1))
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
