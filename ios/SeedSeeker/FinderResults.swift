// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UIKit

struct FinderResults: View {
    let model: AppModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var typeSize
    private var controller: SearchController { model.controller }

    /// Each entry under the name the core gives it and its count — a
    /// cluster's members each with their own count, joined by "or"
    /// (`Wand of Frost ×2 or Wand of Disintegration`), since stacks are the
    /// chips' — and the resin chip as its amount tag (always its first) and
    /// its name.
    static func summary(of query: SavedQuery) -> String {
        let board = query.board
        func counted(_ name: String, _ chip: BoardChip?) -> String {
            name + (chip?.countBadge.map { " \($0.compactText)" } ?? "")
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
                LazyVStack(alignment: .leading, spacing: 10) {
                    if let query = controller.exportQuery {
                        summaryCard(query)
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
                        resultRow(result, number: index + 1).id(result.seed)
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
                    .font(.subheadline.weight(.semibold)).foregroundStyle(AppTheme.seed)
                    .shadow(color: .black, radius: 3)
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
        .background { KeepPanorama().opacity(0.35) }
        .background(AppTheme.surface)
        .clipShape(.rect(cornerRadius: 20))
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
        .frame(minHeight: 30)
    }

    private var emptyResults: some View {
        VStack(spacing: 14) {
            Image(systemName: controller.isImpossibleQuery ? "exclamationmark.magnifyingglass" : "binoculars.fill")
                .font(.system(size: 34, weight: .medium))
                .foregroundStyle(AppTheme.accent)
                .symbolEffect(.breathe, options: .repeating, isActive: controller.isRunning && !reduceMotion)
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
                    Text(result.seed).font(.system(.headline, design: .monospaced)).tracking(1)
                        .foregroundStyle(AppTheme.seed)
                        .lineLimit(typeSize.isAccessibilitySize ? nil : 1).minimumScaleFactor(0.8)
                    Spacer(minLength: 0)
                    if let trinket { ItemSpriteView(item: trinket, pointSize: 24) }
                    Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.secondary)
                }
                .padding(.vertical, 6)
                .frame(minHeight: 62).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(result.seed)
            .accessibilityValue([scouted ? "Last viewed" : nil, trinket?.name].compactMap { $0 }.joined(separator: ", "))
            .accessibilityHint("Scout seed")
            GlassCopyButton(text: result.seed, label: "Copy \(result.seed)", size: 44)
        }
        .padding(.leading, 12).padding(.trailing, 9)
        .background(scouted ? AppTheme.raised : AppTheme.surface, in: .rect(cornerRadius: 18))
        .overlay {
            RoundedRectangle(cornerRadius: 18)
                .strokeBorder(AppTheme.accent.opacity(scouted ? 0.65 : 0), lineWidth: 1)
        }
    }
}
