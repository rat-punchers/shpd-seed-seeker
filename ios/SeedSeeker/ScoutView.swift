// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI
import UIKit

struct ScoutView: View {
    @Bindable var model: ScoutModel
    let query: SavedQuery
    let results: [SeedResult]
    let onSelectResult: (String) -> Void
    @State var choosingDate = false
    @State var selectedDate = Date()
    @State var showingInfo = false
    @State var openMapDepth: Int?
    @State var headerProgress: CGFloat = 0
    @State var inputHeight: CGFloat = 172
    @State var scrollPosition = ScrollPosition(edge: .top)
    @State var scrollOffset: CGFloat = 0
    @State var headerDragOrigin: CGFloat?
    @FocusState var inputFocused: Bool
    @Environment(\.accessibilityReduceMotion) var reduceMotion
    @Namespace var sheetZoom
    @Namespace var inputGlass

    /// Past halfway the header swaps its detail for compact controls. The
    /// swap animates on this flag, not on the scroll-driven progress.
    var headerCollapsed: Bool { headerProgress > 0.5 }
    var resultIndex: Int? {
        results.firstIndex { $0.seed == model.requestedSeed }
    }
    var floors: [Int] {
        guard let world = model.world else { return [] }
        var depths = Set(world.items.map(\.depth))
        depths.formUnion(world.feelings.keys.filter { EngineInfo.shared.levelMapDepths.contains($0) })
        if let last = depths.max() {
            depths.formUnion((1...max(1, last)).filter { EngineInfo.shared.levelMapDepths.contains($0) })
        }
        return depths.sorted()
    }

    var body: some View {
        VStack(spacing: 8) {
            VStack(spacing: 0) {
                seedInput
                    .fixedSize(horizontal: false, vertical: true)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { inputHeight = $0 }
                    .padding(.bottom, 12)
                    .offset(y: -(inputHeight + 12) * headerProgress)
                    .frame(height: (inputHeight + 12) * (1 - headerProgress), alignment: .top)
                    .clipShape(CollapseClip(clipsTop: headerProgress > 0))
                if let world = model.world {
                    summary(world)
                    if resultIndex != nil || !world.trinketOrder.isEmpty {
                        navigation(world).padding(.top, 4)
                    }
                }
            }
            .padding(.horizontal, 16)
            .simultaneousGesture(DragGesture(minimumDistance: 10).onChanged { value in
                guard model.world != nil, abs(value.translation.height) > abs(value.translation.width) else { return }
                if headerDragOrigin == nil { headerDragOrigin = scrollOffset }
                scrollPosition.scrollTo(y: max(0, (headerDragOrigin ?? 0) - value.translation.height))
            }.onEnded { _ in headerDragOrigin = nil })

            ScrollView {
                LazyVStack(spacing: 0, pinnedViews: [.sectionHeaders]) {
                    if let world = model.world {
                        ScoutArtifactDeckView(world: world, matches: model.matches)
                            .padding(.vertical, 4)
                        ForEach(floors, id: \.self) { depth in
                            Section {
                                floorContent(world, depth: depth)
                            } header: {
                                floorHeading(world, depth: depth)
                            }
                        }
                    } else if !model.loading {
                        emptyState.padding(.top, 20)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.bottom, 24)
            }
            .id(model.world?.seed)
            .scrollPosition($scrollPosition)
            .scrollDismissesKeyboard(.interactively)
            .onScrollGeometryChange(for: CGFloat.self) { geometry in
                max(0, geometry.contentOffset.y + geometry.contentInsets.top)
            } action: { _, offset in
                scrollOffset = offset
                headerProgress = model.world == nil ? 0 : min(1, offset / 96)
            }
            .simultaneousGesture(DragGesture(minimumDistance: 32).onEnded { value in
                guard openMapDepth == nil, abs(value.translation.width) >= 64,
                      abs(value.translation.width) > abs(value.translation.height) * 1.5 else { return }
                step(value.translation.width < 0 ? 1 : -1)
            })
            .accessibilityIdentifier("scout-floors")
        }
        .background(AppTheme.background)
        .navigationTitle("Scout")
        .navigationBarTitleDisplayMode(.inline)
        .onChange(of: model.world?.seed) { old, new in
            if old != new {
                headerProgress = 0
                openMapDepth = nil
                scrollPosition = ScrollPosition(edge: .top)
                scrollOffset = 0
                headerDragOrigin = nil
            }
        }
        .onChange(of: model.error) { _, error in
            if error != nil { headerProgress = 0 }
        }
        .sheet(isPresented: $choosingDate) {
            datePicker.navigationTransition(.zoom(sourceID: "date", in: sheetZoom))
        }
        .sheet(isPresented: $showingInfo) {
            if let world = model.world, let mappings = world.itemMappings {
                ScoutSeedInfoView(seed: world.seed, mappings: mappings)
                    .navigationTransition(.zoom(sourceID: "info", in: sheetZoom))
            }
        }
    }

    var seedInput: some View {
        let scoutable = SeedCode.isScoutable(model.input)
        return GlassEffectContainer(spacing: 10) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 10) {
                    HStack(spacing: 6) {
                        TextField("Seed / YYYY-MM-DD", text: Binding(
                            get: { model.input }, set: { model.editInput($0) }))
                            .font(.system(.title3, design: .default))
                            .textInputAutocapitalization(.characters)
                            .autocorrectionDisabled()
                            .keyboardType(.asciiCapable)
                            .submitLabel(.search)
                            .focused($inputFocused)
                            .onSubmit(scoutInput)
                            .disabled(model.loading)
                            .accessibilityIdentifier("scout-run-field")
                        Button {
                            inputFocused = false
                            selectedDate = DailyRunDate.date(model.input) ?? Date()
                            choosingDate = true
                        } label: {
                            Image(systemName: "calendar")
                                .font(.body.weight(.medium))
                                .foregroundStyle(AppTheme.accent)
                                .frame(width: 44, height: 44)
                                .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .matchedTransitionSource(id: "date", in: sheetZoom)
                        .accessibilityLabel("Choose daily run date")
                        .accessibilityIdentifier("scout-date-picker")
                        .disabled(model.loading)
                    }
                    .padding(.leading, 18).padding(.trailing, 6).padding(.vertical, 4)
                    .contentShape(.rect(cornerRadius: 24))
                    .onTapGesture { inputFocused = true }
                    .navigationGlass(.regular.tint(inputFocused ? AppTheme.accent.opacity(0.1) : nil),
                                 in: .rect(cornerRadius: 24))
                    .glassEffectID("field", in: inputGlass)

                    Button { inputFocused = false; onSelectResult(DailyRunDate.code()) } label: {
                        Text("Today")
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(AppTheme.accent)
                            .padding(.horizontal, 16)
                            .frame(maxHeight: .infinity)
                            .contentShape(.rect(cornerRadius: 24))
                            .navigationGlass(.regular.interactive(), in: .rect(cornerRadius: 24))
                            .glassEffectID("today", in: inputGlass)
                    }
                    .buttonStyle(.plain)
                    .disabled(model.loading)
                    .accessibilityIdentifier("scout-today")
                }
                .fixedSize(horizontal: false, vertical: true)

                Button(action: scoutInput) {
                    HStack(spacing: 10) {
                        if model.loading { ProgressView().tint(.secondary) }
                        Text(model.loading ? "Generating world…" :
                             (model.input.first?.isNumber == true ? "Scout daily run" : "Scout seed"))
                            .contentTransition(.interpolate)
                    }
                    .frame(maxWidth: .infinity)
                }
                .buttonStyle(SeedActionStyle())
                .disabled(model.loading || !scoutable)
                if let error = model.error { Text(error).font(.caption).foregroundStyle(.red) }
            }
            .animation(AppTheme.glassSpring(reduceMotion), value: scoutable)
            .animation(AppTheme.glassSpring(reduceMotion), value: model.loading)
            .animation(AppTheme.glassSpring(reduceMotion), value: inputFocused)
        }
        .padding(.top, 4)
        .accessibilityIdentifier("scout-input")
    }

    func scoutInput() {
        guard !model.loading, SeedCode.isScoutable(model.input) else { return }
        inputFocused = false
        onSelectResult(model.input)
    }

    var emptyState: some View {
        VStack(spacing: 14) {
            if let first = results.first {
                Button { onSelectResult(first.seed) } label: {
                    SettingsRow(symbol: "scope", tint: AppTheme.accent, title: first.seed,
                                caption: "Open your first Finder match").fieldPanel()
                }.buttonStyle(.plain)
            }
        }.frame(maxWidth: 600)
    }
}
