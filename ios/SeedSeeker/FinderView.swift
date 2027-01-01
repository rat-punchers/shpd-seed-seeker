// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UIKit

struct FinderView: View {
    @Bindable var model: AppModel
    let sheetZoom: Namespace.ID
    @State private var boardInteraction = RequirementBoardInteraction()
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scenePhase
    @State private var confirmClear = false
    @State private var wide = false

    private var controller: SearchController { model.controller }
    private var requirementCount: Int {
        model.query.board.ordinaryCount
            + (model.query.arcaneResinAuto || model.query.arcaneResin > 0 ? 1 : 0)
    }
    private var canIntroduceGpu: Bool {
        controller.gpuStatus.state == .active && scenePhase == .active
            && (wide || model.showResults) && model.tab == .finder && model.sheet == nil
    }

    var body: some View {
        VStack(spacing: 0) {
            if let title = model.cluster.finderTitle {
                let disconnected = model.cluster.isDisconnected
                Button { model.sheet = .environments } label: {
                    HStack {
                        Label(title, systemImage: disconnected ? "exclamationmark.triangle" : "network")
                        Spacer()
                        Image(systemName: "chevron.right").font(.caption)
                    }
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(disconnected ? AppTheme.curse : AppTheme.accent)
                    .padding(.horizontal, 20)
                    .frame(minHeight: 44)
                    .background((disconnected ? AppTheme.curse : AppTheme.accent).opacity(disconnected ? 0.12 : 0.08))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .matchedTransitionSource(id: "cluster-finder", in: sheetZoom)
            }
            if wide {
                HStack(alignment: .top, spacing: 0) {
                    VStack(spacing: 0) {
                        heading("Requirements", count: requirementCount)
                        queryPage
                        searchBar
                    }
                    Divider()
                    VStack(spacing: 0) {
                        heading("Results", count: controller.foundCount)
                        FinderResults(model: model)
                    }
                }
                .frame(maxWidth: 1280)
            } else {
                Picker("Finder page", selection: $model.showResults) {
                    Text("Requirements (\(requirementCount))").tag(false)
                    Text("Results (\(controller.foundCount))").tag(true)
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 18).padding(.vertical, 8)
                if model.showResults {
                    FinderResults(model: model).transition(.opacity)
                } else {
                    queryPage.transition(.opacity)
                }
            }
        }
        .onGeometryChange(for: Bool.self) { $0.size.width >= 760 } action: { wide = $0 }
        .task(id: canIntroduceGpu) {
            if canIntroduceGpu { await controller.introduceGpu() }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(AppTheme.background)
        .navigationTitle("Seed Seeker")
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if !wide {
                searchBar
                    .background(AppTheme.background)
                    .overlay(alignment: .top) {
                        if model.showResults { Divider() }
                    }
            }
        }
        .overlay { RequirementsLiftOverlay(interaction: boardInteraction) }
        .sensoryFeedback(.impact(weight: .medium), trigger: controller.isRunning) { _, running in running }
        .sensoryFeedback(.success, trigger: controller.state) { _, state in state == .completed }
        .confirmationDialog("Clear saved matches?", isPresented: $confirmClear, titleVisibility: .visible) {
            Button("Clear results", role: .destructive) {
                guard controller.canClearResults else { return }
                controller.clearResults()
                model.importNotice = nil
                model.showResults = false
            }
        } message: { Text("Your requirements will stay on the board.") }
        .toolbar {
            ToolbarItem(placement: .topBarLeading) {
                Button("Presets") { model.sheet = .presets }.disabled(controller.isRunning)
            }
            .matchedTransitionSource(id: "presets", in: sheetZoom)
            ToolbarItem(placement: .topBarTrailing) {
                Button("Settings", systemImage: "gearshape") { model.sheet = .settings }
            }
            .matchedTransitionSource(id: "settings-finder", in: sheetZoom)
            ToolbarItem(placement: .topBarTrailing) {
                Menu {
                    Button("Share & transfer", systemImage: "arrow.left.arrow.right") { model.sheet = .transfer }
                    Button("Import from clipboard", systemImage: "doc.on.clipboard") { model.sheet = .clipboardImport }
                        .disabled(controller.isRunning)
                    Button("Clear results", systemImage: "trash") {
                        confirmClear = true
                    }.disabled(!controller.canClearResults)
                    Divider()
                    Button("Environments", systemImage: "network") { model.sheet = .environments }
                    Button("About and licenses", systemImage: "info.circle") { model.sheet = .about }
                } label: {
                    // Copy search confirms in place, as the app's copy buttons do.
                    Label(model.searchCopied ? "Search copied" : "More options",
                          systemImage: model.searchCopied ? "checkmark" : "ellipsis")
                        .contentTransition(.symbolEffect(.replace))
                        .animation(reduceMotion ? nil : .snappy, value: model.searchCopied)
                }
                .sensoryFeedback(.success, trigger: model.searchCopied) { _, copied in copied }
            }
            .matchedTransitionSource(id: "more-finder", in: sheetZoom)
        }
    }

    private var searchBar: some View {
        FinderAction(model: model, boardInteraction: boardInteraction)
    }

    private func heading(_ title: String, count: Int) -> some View {
        HStack {
            Text(title).font(.title2.bold())
            Text(count.formatted()).font(.headline.monospacedDigit()).foregroundStyle(.secondary)
            Spacer()
        }
        .padding(.horizontal, 20).padding(.vertical, 12)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }

    private var queryPage: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                if let notice = model.importNotice, controller.results.isEmpty {
                    HStack {
                        Label(notice, systemImage: "checkmark.circle.fill")
                            .font(.footnote.weight(.medium)).foregroundStyle(AppTheme.accent)
                        Spacer()
                        Button("Dismiss", systemImage: "xmark") { model.importNotice = nil }
                            .labelStyle(.iconOnly).frame(width: 44, height: 44)
                    }
                }
                RequirementsView(query: $model.query, interaction: boardInteraction)
                    .disabled(controller.isRunning)
                    .fieldPanel()
                if let message = controller.startBlockedMessage ?? model.validationMessage,
                   model.query.slotCount > 0 {
                    Label(message, systemImage: "exclamationmark.triangle")
                        .font(.footnote).foregroundStyle(AppTheme.curse)
                }
                FinderDepthPicker(limit: $model.query.maximumDepth)
                    .disabled(controller.isRunning)
                    .fieldPanel()
                FinderOptions(model: model)
                    .matchedTransitionSource(id: "search-settings", in: sheetZoom)
            }
            .frame(maxWidth: 600, alignment: .leading)
            .padding(.horizontal, 18).padding(.vertical, 8)
            .frame(maxWidth: .infinity)
        }
        .scrollDisabled(boardInteraction.isDragging)
        .scrollEdgeEffectStyle(.soft, for: .vertical)
    }
}
