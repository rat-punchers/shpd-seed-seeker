// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UIKit

struct FinderView: View {
    @Bindable var model: AppModel
    let sheetZoom: Namespace.ID
    @State private var boardInteraction = RequirementBoardInteraction()
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.verticalSizeClass) private var verticalSize
    @Namespace private var selection
    @State private var confirmClear = false
    @State private var wide = false

    private var controller: SearchController { model.controller }
    private var requirementCount: Int {
        model.query.board.ordinaryCount
            + (model.query.arcaneResinAuto || model.query.arcaneResin > 0 ? 1 : 0)
    }
    private var panoramaVisible: Bool {
        verticalSize != .compact && !dynamicTypeSize.isAccessibilitySize && (wide || !model.showResults)
    }
    private var canIntroduceGpu: Bool {
        controller.gpuStatus.state == .active && scenePhase == .active
            && (wide || model.showResults) && model.tab == .finder && model.sheet == nil
    }

    var body: some View {
        VStack(spacing: 0) {
            if panoramaVisible {
                KeepTitle(title: "Seed Seeker", subtitle: "Shattered Pixel Dungeon")
                    .transition(.opacity)
            }
            if let title = model.cluster.finderTitle {
                let disconnected = model.cluster.isDisconnected
                Button { model.sheet = .environments } label: {
                    HStack {
                        Label(title, systemImage: disconnected ? "exclamationmark.triangle" : "network")
                        Spacer()
                        Image(systemName: "chevron.right").font(.caption)
                    }
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(disconnected ? Color.orange : AppTheme.softGreen)
                    .padding(.horizontal, 20)
                    .frame(minHeight: 44)
                    .background((disconnected ? Color.orange : AppTheme.accent).opacity(disconnected ? 0.12 : 0.08))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .matchedTransitionSource(id: "cluster-finder", in: sheetZoom)
            }
            if wide {
                HStack(alignment: .top, spacing: 0) {
                    VStack(spacing: 0) {
                        heading("Requirements", count: requirementCount, selected: true)
                        queryPage
                        searchBar
                    }
                    Divider()
                    VStack(spacing: 0) {
                        heading("Results", count: controller.foundCount, selected: true)
                        FinderResults(model: model)
                    }
                }
                .frame(maxWidth: 1280)
            } else {
                HStack(spacing: 0) {
                    pageButton("Requirements", count: requirementCount, results: false)
                    pageButton("Results", count: controller.foundCount, results: true)
                }
                .overlay(alignment: .bottom) { Divider() }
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
        .navigationTitle(panoramaVisible ? "" : "Seed Seeker")
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if !wide { searchBar }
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
                    Divider()
                    Button("Share search…", systemImage: "square.and.arrow.up", action: model.share)
                        .disabled(model.query.slotCount == 0)
                    Button("Copy search", systemImage: "doc.on.doc", action: model.copySearch)
                        .disabled(model.query.slotCount == 0)
                    Button("Import results…", systemImage: "square.and.arrow.down") { model.showingImporter = true }
                        .disabled(controller.isRunning)
                    Button("Import from clipboard", systemImage: "doc.on.clipboard") { model.sheet = .clipboardImport }
                        .disabled(controller.isRunning)
                    Button("Export results…", systemImage: "doc.badge.arrow.up", action: model.export)
                        .disabled(controller.isRunning || controller.results.isEmpty)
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

    private func pageButton(_ title: String, count: Int, results: Bool) -> some View {
        let selected = results == model.showResults
        return Button {
            withAnimation(reduceMotion ? nil : .snappy(duration: 0.28)) { model.showResults = results }
        } label: {
            heading(title, count: count, selected: selected)
                .overlay(alignment: .bottom) {
                    if selected {
                        Capsule().fill(AppTheme.accent).frame(height: 3)
                            .padding(.horizontal, 18)
                            .matchedGeometryEffect(id: "indicator", in: selection)
                    }
                }
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Show \(title.lowercased())")
        .accessibilityValue("\(count)")
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private func heading(_ title: String, count: Int, selected: Bool) -> some View {
        let layout = dynamicTypeSize.isAccessibilitySize ? AnyLayout(VStackLayout(spacing: 4))
            : AnyLayout(HStackLayout(spacing: 8))
        return layout {
            Text(title).font(.headline)
            Text(count.formatted())
                .font(.caption.monospacedDigit().bold())
                .padding(.horizontal, 8).padding(.vertical, 3)
                .foregroundStyle(selected ? AppTheme.accent : .secondary)
                .background((selected ? AppTheme.accent : Color.secondary).opacity(0.14), in: .capsule)
                .contentTransition(.numericText())
        }
        .foregroundStyle(selected ? .primary : .secondary)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, minHeight: 52)
        .contentShape(.rect)
    }

    private var queryPage: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                if let notice = model.importNotice, controller.results.isEmpty {
                    HStack {
                        Label(notice, systemImage: "checkmark.circle.fill")
                            .font(.footnote.weight(.medium)).foregroundStyle(AppTheme.teal)
                        Spacer()
                        Button("Dismiss", systemImage: "xmark") { model.importNotice = nil }
                            .labelStyle(.iconOnly).frame(width: 44, height: 44)
                    }
                }
                RequirementsView(query: $model.query, interaction: boardInteraction)
                    .disabled(controller.isRunning)
                if let message = controller.startBlockedMessage ?? model.validationMessage,
                   model.query.slotCount > 0 {
                    Label(message, systemImage: "exclamationmark.triangle")
                        .font(.footnote).foregroundStyle(AppTheme.curse)
                }
                Divider()
                FinderDepthPicker(limit: $model.query.maximumDepth)
                    .disabled(controller.isRunning)
                settingsButton
            }
            .frame(maxWidth: 600, alignment: .leading)
            .padding(.horizontal, 20).padding(.vertical, 16)
            .frame(maxWidth: .infinity)
        }
        .scrollDisabled(boardInteraction.isDragging)
        .scrollEdgeEffectStyle(.soft, for: .vertical)
    }

    private var settingsButton: some View {
        Button { model.sheet = .searchSettings } label: {
            HStack(spacing: 13) {
                Image(systemName: "slider.horizontal.3").font(.title3)
                    .foregroundStyle(AppTheme.lavender)
                VStack(alignment: .leading, spacing: 3) {
                    Text("Search settings").font(.subheadline.weight(.semibold))
                    Text(scopeSummary).font(.caption).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.secondary)
            }
            .multilineTextAlignment(.leading)
            .padding(.horizontal, 16).padding(.vertical, 13)
            .background(AppTheme.surface, in: .rect(cornerRadius: 18))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .matchedTransitionSource(id: "search-settings", in: sheetZoom)
    }

    private var scopeSummary: String {
        var parts: [String] = []
        if let quest = model.query.wandmakerQuest { parts.append(quest.label) }
        if model.query.requireBlacksmith { parts.append("smith") }
        if model.query.excludeBlacksmithRewards { parts.append("no smith rewards") }
        let count = model.query.challenges.nonzeroBitCount
        if count > 0 { parts.append("\(count) challenge\(count == 1 ? "" : "s")") }
        if !model.query.autoApplyTrinket { parts.append("AutoTrinket off") }
        if !model.query.floorRequirements.isEmpty {
            parts.append("Required floors: " + model.query.floorRequirements.map { "\($0.depth)" }.joined(separator: ", "))
        }
        return parts.isEmpty ? "Quests, challenges and performance" : parts.joined(separator: " · ")
    }
}
