// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Horizontal region-colored floor jump strip matching `web-v2`'s `DescentRail`:
/// boss skull on 5/10/15/20/25, quest square marker, depth number, and 0–3 notable pips.
struct AnalyzeDescentRail: View {
    let report: SeedReportDocument
    let activeDepth: Int?
    let onJump: (Int) -> Void

    private static let bossDepths: Set<Int> = [5, 10, 15, 20, 25]

    private var questDepths: Set<Int> {
        guard report.hasSection("quests") else { return [] }
        return Set((report.quests ?? []).map(\.depth))
    }

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 4) {
                    ForEach(report.floors) { floor in
                        floorCell(floor)
                            .id("rail-\(floor.depth)")
                    }
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
            }
            .background(.ultraThinMaterial)
            .overlay(alignment: .bottom) {
                Divider().overlay(Color.white.opacity(0.08))
            }
            .onChange(of: activeDepth) { _, depth in
                guard let depth else { return }
                withAnimation(.easeOut(duration: 0.2)) {
                    proxy.scrollTo("rail-\(depth)", anchor: .center)
                }
            }
        }
    }

    private func floorCell(_ floor: SeedReportDocument.Floor) -> some View {
        let color = AnalyzeArt.regionColor(for: floor.depth)
        let isBoss = Self.bossDepths.contains(floor.depth)
        let hasQuest = questDepths.contains(floor.depth)
        let notableCount = AnalyzeReportHelpers.floorGroups(
            floor, quests: report.hasSection("quests") ? (report.quests ?? []) : []
        ).notable.count
        let pips = min(3, notableCount)
        let isActive = activeDepth == floor.depth

        return Button {
            onJump(floor.depth)
        } label: {
            VStack(spacing: 2) {
                Group {
                    if isBoss {
                        Image(systemName: "flame.fill")
                            .font(.system(size: 8, weight: .bold))
                            .foregroundStyle(AppTheme.curse)
                    } else if hasQuest {
                        RoundedRectangle(cornerRadius: 1.5)
                            .fill(AppTheme.seed)
                            .frame(width: 6, height: 6)
                    } else {
                        Color.clear.frame(width: 6, height: 6)
                    }
                }
                .frame(height: 9)

                Text("\(floor.depth)")
                    .font(.system(size: 11, weight: .bold, design: .monospaced))
                    .foregroundStyle(.primary)

                HStack(spacing: 2) {
                    ForEach(0..<pips, id: \.self) { _ in
                        Circle().fill(AppTheme.accent).frame(width: 3.5, height: 3.5)
                    }
                }
                .frame(height: 5)
            }
            .frame(width: 30, height: 42)
            .background(color.opacity(isActive ? 0.34 : 0.16), in: RoundedRectangle(cornerRadius: 7))
            .overlay {
                RoundedRectangle(cornerRadius: 7)
                    .strokeBorder(isActive ? color : color.opacity(0.3), lineWidth: isActive ? 1.5 : 0.75)
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(accessibilityLabel(for: floor, isBoss: isBoss, hasQuest: hasQuest, notable: notableCount))
    }

    private func accessibilityLabel(
        for floor: SeedReportDocument.Floor,
        isBoss: Bool,
        hasQuest: Bool,
        notable: Int
    ) -> String {
        var parts = ["Floor \(floor.depth)", AnalyzeArt.regionName(for: floor.depth)]
        if isBoss { parts.append("boss floor") }
        if hasQuest { parts.append("quest") }
        if notable > 0 { parts.append("\(notable) notable") }
        return parts.joined(separator: ", ")
    }
}

/// Pinned per-floor banner with region accent/texture, feeling or boss icon,
/// alchemy pot badge, clickable held-trinket chip, and Map button.
struct AnalyzeFloorBanner: View {
    let floor: SeedReportDocument.Floor
    let report: SeedReportDocument
    let heldTrinket: SeedReportDocument.ItemRef?
    let onJumpToTrinket: () -> Void
    let onOpenMap: () -> Void
    @State private var showingPotInfo = false

    private static let bossDepths: Set<Int> = [5, 10, 15, 20, 25]

    private var isBoss: Bool { Self.bossDepths.contains(floor.depth) }
    private var regionColor: Color { AnalyzeArt.regionColor(for: floor.depth) }
    private var alchemyPots: [SeedReportDocument.Appearance] {
        guard report.hasSection("alchemyPots") else { return [] }
        return (floor.appearances ?? []).filter { $0.kind == "alchemy_pot" }
    }

    var body: some View {
        HStack(spacing: 10) {
            leadingBadge
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 6) {
                    Text("Floor \(floor.depth)")
                        .font(.subheadline.weight(.bold))
                    Text(AnalyzeArt.regionName(for: floor.depth))
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
                if !isBoss, let feeling = AnalyzeReportHelpers.feelingLabel(floor.feeling) {
                    Text(feeling)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
            Spacer(minLength: 4)
            if !alchemyPots.isEmpty {
                alchemyPotButton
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
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .background {
            ZStack {
                AppTheme.surface
                regionColor.opacity(0.18)
                HStack(spacing: 0) {
                    regionColor.frame(width: 4)
                    Spacer()
                }
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 10))
        .overlay {
            RoundedRectangle(cornerRadius: 10)
                .strokeBorder(regionColor.opacity(0.32), lineWidth: 1)
        }
    }

    @ViewBuilder
    private var leadingBadge: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 8)
                .fill(regionColor.opacity(0.26))
            if floor.depth == 5 {
                AnalyzeFilmSprite(spec: AnalyzeArt.gooBoss, scale: 1.4)
            } else if isBoss {
                Image(systemName: "crown.fill")
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(AppTheme.seed)
            } else if report.hasSection("feelings"),
                      let feeling = FloorFeeling.fromReport(floor.feeling) {
                FloorFeelingSpriteView(feeling: feeling)
            } else {
                Image(systemName: "stairs")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(regionColor)
            }
        }
        .frame(width: 34, height: 34)
    }

    private var alchemyPotButton: some View {
        Button {
            showingPotInfo = true
        } label: {
            Group {
                if let cg = AnalyzeArt.alchemyPotImage(depth: floor.depth) {
                    Image(decorative: cg, scale: 1)
                        .interpolation(.none)
                        .resizable()
                        .scaledToFit()
                        .frame(width: 20, height: 20)
                } else {
                    Image(systemName: "flask.fill")
                        .font(.caption)
                        .foregroundStyle(AppTheme.teal)
                }
            }
            .padding(5)
            .background(AppTheme.raised, in: RoundedRectangle(cornerRadius: 7))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(alchemyPotDescription)
        .popover(isPresented: $showingPotInfo) {
            Text(alchemyPotDescription)
                .font(.caption)
                .padding(12)
                .frame(maxWidth: 240)
                .presentationCompactAdaptation(.popover)
        }
    }

    private var alchemyPotDescription: String {
        alchemyPots.map { pot in
            var parts = ["Alchemy pot"]
            if let room = pot.room { parts.append(AnalyzeReportHelpers.humanize(room).lowercased()) }
            if pot.secret { parts.append("in a secret room") }
            return parts.joined(separator: ", ")
        }.joined(separator: "\n")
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
