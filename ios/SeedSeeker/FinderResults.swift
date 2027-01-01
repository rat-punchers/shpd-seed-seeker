// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UIKit

struct FinderResults: View {
    let model: AppModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var typeSize
    private var controller: SearchController { model.controller }

    /// Preserve upgrade and stack constraints on each alternative. Resin
    /// carries its amount separately in the first tag.
    static func summary(of query: SavedQuery) -> String {
        let board = query.board
        func counted(_ name: String, _ chip: BoardChip?) -> String {
            guard let chip else { return name }
            let badges = [chip.countBadge, chip.totalBadge].compactMap { $0?.compactText }
            let upgrades = chip.tags.filter(\.isUpgrade).map(\.text)
            return ([name] + upgrades + badges).joined(separator: " ")
        }
        var parts = board.items.map { item -> String in
            let name = item.cluster == nil
                ? counted(item.name, item.chips.first)
                : item.chips.map { counted($0.name, $0) }.joined(separator: " or ")
            return (item.blanket ? "Blanket: " : "") + name
        }
        if let resin = board.resin {
            let amount = resin.tags.first.map { "\($0.text) " } ?? ""
            parts.append(amount + resin.name)
        }
        return parts.joined(separator: " · ")
    }

    private var status: String {
        if controller.isRunning {
            if controller.isPreparing { return "Preparing search" }
            if controller.refineProgress != nil { return "Checking saved seeds" }
            return controller.refinedOf == nil ? "Searching" : "Finding more seeds"
        }
        if controller.isImported { return "Imported seeds" }
        switch controller.state {
        case .cancelled: return "Search cancelled"
        case .completed: return "Search complete"
        case .failed: return "Search failed"
        default: return "Saved results"
        }
    }

    private var emptyMessage: String {
        if controller.isRunning { return "Waiting for the first match…" }
        if controller.isImpossibleQuery {
            return controller.impossibleReason ?? "No seed can satisfy these requirements."
        }
        if controller.state == .completed { return "No matches. Try a deeper floor limit or fewer requirements." }
        return "Search to see matching seeds here. Open a seed to explore its dungeon."
    }

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    if let query = controller.exportQuery {
                        summaryCard(query).padding(.bottom, 10)
                    }
                    if controller.showsGpuIntro {
                        GpuIntroNote(controller: controller).transition(.opacity)
                    }
                    if let notice = model.importNotice {
                        Text(notice).font(.footnote).foregroundStyle(.secondary).padding(.vertical, 4)
                    }
                    if let message = controller.message {
                        Text(message).font(.footnote).foregroundStyle(AppTheme.curse)
                    }
                    if controller.results.isEmpty {
                        emptyResults
                    } else {
                        listHeading(proxy)
                    }
                    ForEach(controller.results.enumerated(), id: \.element.seed) { index, result in
                        resultRow(result, number: index + 1)
                            .overlay(alignment: .bottom) {
                                if index + 1 < controller.results.count { Divider().padding(.leading, 48) }
                            }
                            .id(result.seed)
                    }
                }
                .frame(maxWidth: 680, alignment: .leading)
                .padding(.horizontal, 16).padding(.vertical, 14)
                .frame(maxWidth: .infinity)
                .animation(reduceMotion ? nil : .snappy, value: controller.showsGpuIntro)
            }
        }
    }

    private func summaryCard(_ query: SavedQuery) -> some View {
        let summary = Self.summary(of: query)
        return VStack(alignment: .leading, spacing: 7) {
            HStack {
                if controller.isRunning {
                    ProgressView().controlSize(.small).tint(AppTheme.accent)
                }
                Text(status).font(.headline)
                Spacer()
                Text("Floor \(query.maximumDepth)")
                    .font(.subheadline.weight(.semibold)).foregroundStyle(AppTheme.accent)
            }
            if !summary.isEmpty {
                Text(summary).lineLimit(3).font(.subheadline)
            }
            if !controller.isRunning && controller.scannedSeeds > 0 {
                Text("\(controller.scannedSeeds.formatted()) scanned in \(NumberFormat.duration(controller.elapsed))")
                    .font(.footnote.monospacedDigit()).foregroundStyle(.secondary)
            }
        }
        .padding(16)
        .background(AppTheme.surface)
        .clipShape(.rect(cornerRadius: 16))
        .accessibilityElement(children: .combine)
    }

    private func listHeading(_ proxy: ScrollViewProxy) -> some View {
        HStack {
            Text(controller.results.count < controller.foundCount
                 ? "First \(controller.results.count) matches" : "Matching seeds")
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(.secondary)
                .accessibilityAddTraits(.isHeader)
            Spacer()
            if let seed = controller.selectedSeed, controller.results.contains(where: { $0.seed == seed }) {
                Button {
                    withAnimation(reduceMotion ? nil : .snappy) { proxy.scrollTo(seed, anchor: .center) }
                } label: {
                    Label("Last viewed", systemImage: "scope").font(.subheadline)
                        .frame(minHeight: 44)
                }
                .accessibilityHint("Scroll to \(seed)")
            }
        }
        .frame(minHeight: 40)
    }

    private var emptyResults: some View {
        VStack(spacing: 14) {
            Text(emptyMessage).font(.subheadline).foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 48).padding(.horizontal, 24)
    }

    private func resultRow(_ result: SeedResult, number: Int) -> some View {
        let scouted = controller.selectedSeed == result.seed
        let trinket = result.selectedTrinket.flatMap { ItemCatalog.findById($0) }
        return HStack(spacing: 8) {
            Button { model.scoutResult(result.seed) } label: {
                HStack(spacing: 12) {
                    if !typeSize.isAccessibilitySize {
                        Group {
                            if scouted { Image(systemName: "eye.fill") }
                            else { Text(number.formatted(.number.grouping(.never))) }
                        }
                        .font(.caption.monospacedDigit().weight(.medium))
                        .foregroundStyle(scouted ? AppTheme.accent : .secondary)
                        .frame(minWidth: 28)
                    }
                    Text(result.seed).font(.body.monospacedDigit().weight(.medium))
                        .foregroundStyle(AppTheme.accent)
                        .lineLimit(typeSize.isAccessibilitySize ? nil : 1).minimumScaleFactor(0.8)
                    Spacer(minLength: 0)
                    if let trinket { ItemSpriteView(item: trinket, pointSize: 24) }
                }
                .padding(.vertical, 6)
                .frame(minHeight: 52).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(result.seed)
            .accessibilityValue([scouted ? "Last viewed" : nil, trinket?.name].compactMap { $0 }.joined(separator: ", "))
            .accessibilityHint("Scout seed")
            GlassCopyButton(text: result.seed, label: "Copy \(result.seed)", size: 44, inline: true)
        }
        .padding(.leading, 12).padding(.trailing, 9)
        .background(scouted ? AppTheme.accent.opacity(0.09) : AppTheme.surface)
        .clipShape(UnevenRoundedRectangle(
            topLeadingRadius: number == 1 ? 16 : 0,
            bottomLeadingRadius: number == controller.results.count ? 16 : 0,
            bottomTrailingRadius: number == controller.results.count ? 16 : 0,
            topTrailingRadius: number == 1 ? 16 : 0))
    }
}
