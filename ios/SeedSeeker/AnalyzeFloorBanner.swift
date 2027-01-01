// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct AnalyzeAlchemyPotButton: View {
    let depth: Int
    let alchemyPots: [SeedReportDocument.Appearance]
    @State private var showingInfo = false

    private var description: String { AnalyzeReportHelpers.alchemyPotDescription(alchemyPots) }

    var body: some View {
        Button { showingInfo = true } label: {
            Image(systemName: "flask").frame(width: 44, height: 44).contentShape(.rect)
        }
        .accessibilityLabel(description)
        .popover(isPresented: $showingInfo) {
            VStack(alignment: .leading, spacing: 6) {
                Text("Floor \(depth)").font(.headline)
                Text(description).font(.subheadline).fixedSize(horizontal: false, vertical: true)
            }
            .padding(16).frame(maxWidth: 275)
            .presentationBackground(AppTheme.surface).presentationCompactAdaptation(.popover)
        }
    }
}

struct FloorTitle: View {
    let title: String
    let depth: Int
    var feeling: FloorFeeling?

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.headline)
            let detail = feeling.flatMap { $0 == .none ? nil : $0.label }
            Text([DungeonRegion.regionName(for: depth), detail].compactMap { $0 }.joined(separator: " · "))
                .font(.caption).foregroundStyle(.secondary)
        }
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
    }
}

struct AnalyzeFloorBanner: View {
    let floor: SeedReportDocument.Floor
    let report: SeedReportDocument
    let heldTrinket: SeedReportDocument.ItemRef?
    let onJumpToTrinket: () -> Void
    let onOpenMap: () -> Void
    @Environment(\.dynamicTypeSize) private var type

    private var feeling: FloorFeeling? {
        report.hasSection("feelings") ? FloorFeeling.fromReport(floor.feeling) : nil
    }

    var body: some View {
        let layout = type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0))
            : AnyLayout(HStackLayout(spacing: 6))
        layout {
            FloorTitle(title: "Floor \(floor.depth)", depth: floor.depth, feeling: feeling)
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 4) {
                let pots = AnalyzeReportHelpers.alchemyPots(for: floor, in: report)
                if !pots.isEmpty {
                    AnalyzeAlchemyPotButton(depth: floor.depth, alchemyPots: pots)
                }
                if let heldTrinket {
                    Button(action: onJumpToTrinket) {
                        ReportSpriteView(spriteIndex: heldTrinket.spriteIndex, icon: nil)
                            .frame(width: 44, height: 44).contentShape(.rect)
                    }
                    .accessibilityLabel("Held trinket: \(heldTrinket.name). Jump to Catalyst offers.")
                    .contextMenu {
                        Button(heldTrinket.name, action: onJumpToTrinket)
                    }
                }
                if EngineInfo.shared.levelMapDepths.contains(floor.depth) {
                    Button("Map", systemImage: "map", action: onOpenMap)
                        .font(.subheadline.weight(.medium))
                        .buttonStyle(.bordered)
                        .accessibilityLabel("Map of floor \(floor.depth)")
                }
            }
        }
        .padding(.vertical, 6)
        .background(AppTheme.background)
        .overlay(alignment: .bottom) { Divider() }
    }
}

struct AnalyzeMapHeader: View {
    let depth: Int
    let branch: Int
    let title: String
    let feeling: FloorFeeling?
    let alchemyPots: [SeedReportDocument.Appearance]
    let onClose: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            FloorTitle(title: title, depth: depth, feeling: branch == 0 ? feeling : nil)
            Spacer(minLength: 4)
            if branch == 0, !alchemyPots.isEmpty {
                AnalyzeAlchemyPotButton(depth: depth, alchemyPots: alchemyPots)
            }
            Button("Close map", systemImage: "xmark", action: onClose)
                .labelStyle(.iconOnly)
                .buttonStyle(.glass)
                .buttonBorderShape(.circle)
                .controlSize(.large)
        }
        .padding(.horizontal, 16).padding(.vertical, 8)
        .background(AppTheme.background)
    }
}
