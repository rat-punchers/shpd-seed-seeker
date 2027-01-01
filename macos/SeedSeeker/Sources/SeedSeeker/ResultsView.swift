// SPDX-License-Identifier: GPL-3.0-or-later
import AppKit
import SeedSeekerKit
import SwiftUI

/// Pins are local to a search window. Keep the engine's order within each
/// group and leave the underlying collection (including exports) untouched.
struct ResultPins {
    private(set) var seeds: Set<String> = []

    mutating func toggle(_ seed: String) {
        if !seeds.insert(seed).inserted { seeds.remove(seed) }
    }

    func ordered(_ results: [SeedResult]) -> [SeedResult] {
        guard !seeds.isEmpty else { return results }
        return results.filter { seeds.contains($0.seed) } + results.filter { !seeds.contains($0.seed) }
    }
}

struct ResultsView: View {
    let controller: SearchController
    @Binding var pins: ResultPins
    let scout: (String) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Text("Results").font(.system(size: 20, weight: .bold))
                    Spacer()
                    Text(controller.results.count, format: .number)
                        .font(.system(.body, design: .rounded).bold().monospacedDigit())
                        .foregroundStyle(Color.iris)
                        .padding(.horizontal, 9).padding(.vertical, 3)
                        .background(Color.iris.opacity(0.12), in: Capsule())
                        .accessibilityLabel("\(controller.results.count) listed seeds")
                }
                ResultsStatusView(controller: controller)
            }.padding(16)
            GpuIntroNote(controller: controller)
            Divider()
            if controller.results.isEmpty {
                VStack(spacing: 10) {
                    if controller.isRunning {
                        ProgressView().controlSize(.small)
                        Text("Waiting for a match…").font(.headline)
                        Text("New seeds will appear here as the search runs.").font(.callout)
                    } else {
                        Image(systemName: "magnifyingglass").font(.title).foregroundStyle(Color.iris)
                        Text("No results").font(.headline)
                        Text(controller.isImpossibleQuery ? "Review the conditions in the builder." :
                             "Try a higher floor limit or fewer requirements.").font(.callout)
                    }
                }
                .multilineTextAlignment(.center).padding(.horizontal, 18)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ResultsList(controller: controller, pins: $pins, scout: scout)
                Divider()
                HStack {
                    Label("J / K", systemImage: "arrow.up.arrow.down")
                    Spacer()
                    Text("⌘C  Copy seed")
                }
                .font(.callout).foregroundStyle(.secondary)
                .padding(.horizontal, 16).frame(height: 38)
            }
        }
        .background(Color.workspace)
        .background { GpuIntroTrigger(controller: controller) }
    }
}

/// Keep progress ticks outside native list selection. Numbering the rows
/// before building them keeps a full 1,024-result list linear.
private struct ResultsList: View {
    let controller: SearchController
    @Binding var pins: ResultPins
    let scout: (String) -> Void

    var body: some View {
        let rows = pins.ordered(controller.results)
        ScrollViewReader { proxy in
            List(Array(rows.enumerated()), id: \.element.id, selection: Bindable(controller).selectedSeed) { index, row in
                let pinned = pins.seeds.contains(row.seed)
                HStack(spacing: 8) {
                    Text("\(index + 1)").font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary).frame(width: 27, alignment: .leading)
                    Text(row.seed).font(.system(.body, design: .monospaced).weight(.medium)).fixedSize()
                    if let id = row.selectedTrinket, let item = ItemCatalog.findById(id) {
                        ItemSpriteView(item: item, pointSize: 16, label: item.name).help(item.name)
                    }
                    Spacer(minLength: 0)
                    Button { pins.toggle(row.seed) } label: {
                        Image(systemName: pinned ? "pin.fill" : "pin")
                            .foregroundStyle(pinned ? Color.iris : .secondary.opacity(0.75))
                            .frame(width: 24, height: 26).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help(pinned ? "Unpin this seed" : "Pin this seed to the top of this window")
                    .accessibilityLabel((pinned ? "Unpin " : "Pin ") + row.seed)
                }
                .frame(height: 31).contentShape(Rectangle())
                .tag(row.seed)
                .listRowSeparator(.hidden)
                .contextMenu {
                    Button("Scout Seed", systemImage: "map") { scout(row.seed) }
                    Button("Copy Seed", systemImage: "doc.on.doc") { copy(row.seed) }
                    Button(pinned ? "Unpin" : "Pin to Top", systemImage: pinned ? "pin.slash" : "pin") {
                        pins.toggle(row.seed)
                    }
                }
            }
            .listStyle(.inset)
            .scrollContentBackground(.hidden)
            .onChange(of: controller.selectedSeed) {
                if let seed = controller.selectedSeed { proxy.scrollTo(seed) }
            }
            .background {
                Button("Copy Selected") { if let seed = controller.selectedSeed { copy(seed) } }
                    .keyboardShortcut("c", modifiers: .command).hidden().frame(width: 0, height: 0)
            }
        }
    }

    private func copy(_ seed: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(seed, forType: .string)
    }
}

struct ResultsStatusView: View {
    let controller: SearchController

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            if controller.isRunning {
                HStack {
                    Label(controller.isPreparing ? "Preparing" : controller.refineProgress == nil ? "Searching" : "Refining",
                          systemImage: "waveform.path.ecg")
                        .font(.headline).foregroundStyle(Color.iris)
                    Spacer(minLength: 0)
                    if controller.showsGpuTag { GpuTag(info: controller.gpuInfo) }
                }
                if let progress = controller.refineProgress {
                    Text("Rechecked \(progress.checked) of \(progress.total) seeds")
                    ProgressView(value: Double(progress.checked), total: Double(max(progress.total, 1)))
                } else if !controller.isPreparing {
                    metric("Speed", NumberFormat.seedRate(controller.seedsPerSecond) + " seeds/s")
                    metric("Searched", NumberFormat.si(Double(controller.scannedSeeds)))
                    metric("Elapsed", NumberFormat.duration(controller.elapsed))
                    metric("Chance", controller.probabilityLabel)
                    metric("Est. per match", NumberFormat.estimateDuration(controller.timeToSeed))
                }
            } else if controller.isImported {
                Label("Imported", systemImage: "square.and.arrow.down")
                    .foregroundStyle(Color.iris)
                if controller.importedDropped > 0 {
                    Text("\(controller.importedDropped) duplicate or over-limit entries dropped")
                }
            } else if controller.isImpossibleQuery {
                Label("Impossible query", systemImage: "exclamationmark.triangle")
                    .foregroundStyle(Color.shatteredYellow)
                Text(controller.impossibleReason ?? "No seed can satisfy this combination of requirements.")
            } else if let state = controller.state {
                if state == .failed {
                    Label("Failed (error \(controller.errorCode))", systemImage: "exclamationmark.circle")
                        .foregroundStyle(.red)
                    if let message = controller.message { Text(message) }
                } else {
                    Label(state == .completed ? "Completed" : "Cancelled",
                          systemImage: state == .completed ? "checkmark.circle" : "stop.circle")
                    if controller.scannedSeeds > 0 {
                        metric("Searched", NumberFormat.si(Double(controller.scannedSeeds)))
                    }
                }
            }
        }
        .font(.callout).foregroundStyle(.secondary)
    }

    private func metric(_ name: String, _ value: String) -> some View {
        HStack {
            Text(name)
            Spacer(minLength: 4)
            Text(value).monospacedDigit().foregroundStyle(Color.primary)
        }
    }
}
