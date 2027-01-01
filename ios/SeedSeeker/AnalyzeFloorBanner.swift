// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Leading 36×36 region-tinted badge shared by `AnalyzeFloorBanner` and `AnalyzeMapHeader`.
struct AnalyzeFloorBadge: View {
    let depth: Int
    var branch: Int = 0
    let feeling: FloorFeeling?

    private var regionColor: Color { AnalyzeArt.regionColor(for: depth) }

    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 8)
                .fill(regionColor.opacity(0.26))
            if branch != 0 {
                Image(systemName: "arrow.branch")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(AppTheme.teal)
            } else if let boss = AnalyzeArt.bossFilms[depth] {
                let scale = min(30 / CGFloat(boss.cellWidth), 30 / CGFloat(boss.cellHeight))
                AnalyzeFilmSprite(spec: boss, scale: scale)
            } else if let feeling, feeling != .none {
                AnalyzeDungeonIcon(kind: .feeling(feeling), pointSize: 24)
            } else {
                AnalyzeDungeonIcon(kind: .stairs, pointSize: 24)
            }
        }
        .frame(width: 36, height: 36)
    }
}

/// Lowered unclipped 16×20 region alchemy pot button with room/secret popover.
struct AnalyzeAlchemyPotButton: View {
    let depth: Int
    let alchemyPots: [SeedReportDocument.Appearance]
    @State private var showingInfo = false

    private var description: String {
        AnalyzeReportHelpers.alchemyPotDescription(alchemyPots)
    }

    var body: some View {
        Button {
            showingInfo = true
        } label: {
            ZStack(alignment: .bottom) {
                if let cg = AnalyzeArt.alchemyPotImage(depth: depth) {
                    Image(decorative: cg, scale: 1)
                        .interpolation(.none)
                        .resizable()
                        .scaledToFit()
                        .frame(width: 24, height: 30)
                        .padding(.top, 4)
                } else {
                    Image(systemName: "flask.fill")
                        .font(.caption)
                        .foregroundStyle(AppTheme.teal)
                }
            }
            .frame(width: 36, height: 36, alignment: .center)
            .background(AppTheme.raised, in: RoundedRectangle(cornerRadius: 9))
            .frame(width: 44, height: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(description)
        .popover(isPresented: $showingInfo) {
            VStack(alignment: .leading, spacing: 8) {
                Label("Alchemy · Floor \(depth)", systemImage: "flask.fill")
                    .font(.headline).foregroundStyle(AppTheme.teal)
                Text(description).font(.subheadline).fixedSize(horizontal: false, vertical: true)
            }
            .padding(16).frame(maxWidth: 275)
            .presentationBackground(AppTheme.surface).presentationCompactAdaptation(.popover)
        }
    }
}

/// Shared region-tinted banner card background.
private struct AnalyzeBannerSurface: ViewModifier {
    let regionColor: Color

    func body(content: Content) -> some View {
        content
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background {
                ZStack {
                    AppTheme.surface
                    regionColor.opacity(0.18)
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: 10))
            .overlay {
                RoundedRectangle(cornerRadius: 10)
                    .strokeBorder(regionColor.opacity(0.32), lineWidth: 1)
            }
    }
}

/// Pinned per-floor banner with region accent, feeling or boss icon,
/// alchemy pot badge, clickable held-trinket chip, and Map button.
struct AnalyzeFloorBanner: View {
    let floor: SeedReportDocument.Floor
    let report: SeedReportDocument
    let heldTrinket: SeedReportDocument.ItemRef?
    let onJumpToTrinket: () -> Void
    let onOpenMap: () -> Void

    private static let bossDepths: Set<Int> = [5, 10, 15, 20, 25]

    private var isBoss: Bool { Self.bossDepths.contains(floor.depth) }
    private var regionColor: Color { AnalyzeArt.regionColor(for: floor.depth) }
    private var feeling: FloorFeeling? {
        guard report.hasSection("feelings") else { return nil }
        return FloorFeeling.fromReport(floor.feeling)
    }
    private var alchemyPots: [SeedReportDocument.Appearance] {
        AnalyzeReportHelpers.alchemyPots(for: floor, in: report)
    }

    var body: some View {
        HStack(spacing: 10) {
            AnalyzeFloorBadge(depth: floor.depth, feeling: feeling)
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 6) {
                    Text("Floor \(floor.depth)")
                        .font(.subheadline.weight(.bold))
                    Text(AnalyzeArt.regionName(for: floor.depth))
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
                if !isBoss, let feeling {
                    Text(feeling.label)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
            Spacer(minLength: 4)
            if !alchemyPots.isEmpty {
                AnalyzeAlchemyPotButton(depth: floor.depth, alchemyPots: alchemyPots)
            }
            if let heldTrinket {
                heldTrinketChip(heldTrinket)
            }
            if EngineInfo.shared.levelMapDepths.contains(floor.depth) {
                Button("Map", systemImage: "map", action: onOpenMap)
                    .font(.caption.weight(.semibold))
                    .labelStyle(.titleAndIcon)
                    .buttonStyle(.glass)
                    .controlSize(.small)
            }
        }
        .modifier(AnalyzeBannerSurface(regionColor: regionColor))
        // The banner's own surface is opaque, so pinned, it covers the content
        // scrolling under it; the transparent gap above it shows that content
        // between the floor rail and the banner.
        .padding(.top, 8)
        .padding(.bottom, 4)
    }

    private func heldTrinketChip(_ ref: SeedReportDocument.ItemRef) -> some View {
        Button(action: onJumpToTrinket) {
            HStack(spacing: 4) {
                if let item = ItemCatalog.findById(ref.id) {
                    ItemSpriteView(item: item, pointSize: 16)
                } else {
                    ReportSpriteView(spriteIndex: ref.spriteIndex, icon: nil, pointSize: 16)
                }
            }
            .padding(5)
            .background(AppTheme.accent.opacity(0.22), in: RoundedRectangle(cornerRadius: 7))
            .overlay {
                RoundedRectangle(cornerRadius: 7)
                    .strokeBorder(AppTheme.accent.opacity(0.55), lineWidth: 1)
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Held trinket: \(ref.name). Jump to Catalyst offers.")
    }
}

/// Floor map dialog header mirroring `AnalyzeFloorBanner` with region info,
/// feeling, alchemy pot sprite, and Close control.
struct AnalyzeMapHeader: View {
    let depth: Int
    let branch: Int
    let title: String
    let feeling: FloorFeeling?
    let alchemyPots: [SeedReportDocument.Appearance]
    let onClose: () -> Void

    private static let bossDepths: Set<Int> = [5, 10, 15, 20, 25]

    private var isBoss: Bool { branch == 0 && Self.bossDepths.contains(depth) }
    private var regionColor: Color { AnalyzeArt.regionColor(for: depth) }

    var body: some View {
        HStack(spacing: 10) {
            AnalyzeFloorBadge(depth: depth, branch: branch, feeling: branch == 0 ? feeling : nil)
            VStack(alignment: .leading, spacing: 1) {
                if branch == 0 {
                    HStack(spacing: 6) {
                        Text(title)
                            .font(.subheadline.weight(.bold))
                            .lineLimit(1)
                        Text(AnalyzeArt.regionName(for: depth))
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    if !isBoss, let feeling, feeling != .none {
                        Text(feeling.label)
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                } else {
                    Text(title)
                        .font(.subheadline.weight(.bold))
                        .lineLimit(1)
                        .minimumScaleFactor(0.85)
                    Text(AnalyzeArt.regionName(for: depth))
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
            }
            Spacer(minLength: 4)
            if branch == 0, !alchemyPots.isEmpty {
                AnalyzeAlchemyPotButton(depth: depth, alchemyPots: alchemyPots)
            }
            Button("Close map", systemImage: "xmark", action: onClose)
                .labelStyle(.iconOnly)
                .font(.subheadline.weight(.semibold))
                .buttonStyle(.glass)
                .buttonBorderShape(.circle)
        }
        .modifier(AnalyzeBannerSurface(regionColor: regionColor))
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
    }
}
