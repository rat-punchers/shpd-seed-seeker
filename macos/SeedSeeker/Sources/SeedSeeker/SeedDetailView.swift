import SeedSeekerKit
import SwiftUI

struct SeedDetailView: View {
    @Bindable var model: ScoutViewModel
    let onScoutSeed: (String) -> Void
    let resultPosition: ResultPosition?
    let onNavigateResult: (Int) -> Void
    let onLibrary: () -> Void

    @State private var scrollState = ScoutScrollState()
    @State private var editingSeed = false
    @State private var visibleMapDepths: Set<Int> = [1]
    @State private var showSeedInfo = false
    @State private var copied = false

    private func selectTrinket(_ id: String) {
        guard let world = model.world, !model.loading else { return }
        let selected = world.selectedTrinket == id ? nil : id
        if let floor = scrollState.floorFrames.sorted(by: { $0.value.minY < $1.value.minY }).first(where: { $0.value.maxY > 0 }) {
            scrollState.pendingAnchor = (world.seed, selected, floor.key, floor.value.minY)
        }
        // A trinket switch replays the displayed world. A missing captured
        // query stays missing; edits in the search pane belong to a new Scout.
        model.scout(world.seed, challenges: model.renderedChallenges,
                    query: model.renderedQuery, trinket: selected ?? "none")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            Divider()
            if let world = model.world, let inventory = model.inventory {
                manifest(world, inventory)
            } else {
                VStack(spacing: 8) {
                    if model.loading { ProgressView().controlSize(.small) }
                    Text(model.loading ? "Scouting…" : "Choose a result or enter a seed.")
                }
                .foregroundStyle(.secondary).frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .sheet(isPresented: $showSeedInfo) {
            if let world = model.world, let mappings = world.itemMappings {
                SeedInfoView(seed: world.seed, mappings: mappings)
            }
        }
        .onChange(of: model.world?.seed) { showSeedInfo = false; editingSeed = false }
        .onChange(of: model.loading) { if !model.loading && model.error == nil { editingSeed = false } }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 7) {
                Button("Presets", systemImage: "chevron.left", action: onLibrary)
                    .labelStyle(.iconOnly).navigationButton()
                    .help("Return to presets  ⌘[").keyboardShortcut("[")
                if let position = resultPosition {
                    HStack(spacing: 6) {
                        Button("Previous seed", systemImage: "chevron.up") { onNavigateResult(-1) }
                            .disabled(position.index == 0).help("Previous seed  K")
                        Text("\(position.index + 1)/\(position.total)").font(.caption).monospacedDigit()
                            .accessibilityLabel("Result \(position.index + 1) of \(position.total)")
                        Button("Next seed", systemImage: "chevron.down") { onNavigateResult(1) }
                            .disabled(position.index + 1 >= position.total).help("Next seed  J")
                    }
                    .fixedSize().buttonStyle(.borderless).labelStyle(.iconOnly).navigationGroup()
                }
                if let world = model.world {
                    Button {
                        editingSeed.toggle()
                    } label: {
                        HStack(spacing: 4) {
                            Text(world.seed).fontWeight(.medium).monospacedDigit()
                            Image(systemName: editingSeed ? "chevron.up" : "chevron.down").font(.caption)
                        }
                    }
                    .buttonStyle(.plain).help("Scout another seed or date  ⌘L")
                    .accessibilityLabel("Seed \(world.seed). Change seed or date")
                    .background {
                        Button("Enter seed") { editingSeed = true }.keyboardShortcut("l").hidden()
                    }
                    Button(copied ? "Copied" : "Copy Seed", systemImage: copied ? "checkmark" : "doc.on.doc") {
                        NSPasteboard.general.clearContents()
                        copied = NSPasteboard.general.setString(world.seed, forType: .string)
                    }
                    .labelStyle(.iconOnly).buttonStyle(.borderless).help("Copy \(world.seed)")
                    .task(id: copied) {
                        guard copied else { return }
                        do { try await Task.sleep(for: .seconds(1.5)) } catch { return }
                        copied = false
                    }
                    .onChange(of: world.seed) { copied = false }
                    Spacer(minLength: 0)
                    if model.loading { ProgressView().controlSize(.small) }
                    if !world.trinketOrder.isEmpty {
                        TrinketMenu(world: world, loading: model.loading, onSelect: selectTrinket)
                            .labelStyle(.iconOnly)
                    }
                    if world.itemMappings != nil {
                        Button("Identities", systemImage: "eye") { showSeedInfo = true }
                            .labelStyle(.iconOnly).navigationButton()
                            .help("Potion colors, scroll runes and ring gems")
                    }
                } else { Text("Scout a seed").fontWeight(.medium) }
            }
            if editingSeed || model.world == nil || model.error != nil {
                SeedEntry(model: model, onScout: onScoutSeed, focusOnAppear: model.world != nil)
            }
        }
        .padding(.horizontal, 11).padding(.vertical, 8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.inspector)
    }

    private func resetNavigation(_ proxy: ScrollViewProxy) {
        model.browser.resetSelection()
        scrollState.pendingAnchor = nil
        proxy.scrollTo("start", anchor: .top)
    }

    private func manifest(_ world: ScoutWorld, _ inventory: ScoutInventory) -> some View {
        let results = inventory.results(model.browser)
        return ScrollViewReader { proxy in
            let move: (Bool) -> Void = { backwards in
                guard let id = results.next(after: model.browser.selection, backwards: backwards) else { return }
                model.browser.selection = id
                model.browser.detail = nil
                proxy.scrollTo(id, anchor: .center)
            }
            VStack(spacing: 0) {
                FloorIndex(state: $model.browser, results: results, marks: model.matches, jump: { depth in
                    model.browser.resetSelection()
                    proxy.scrollTo(depth, anchor: .top)
                }, move: move)
                Divider()
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        Color.clear.frame(height: 0).id("start")
                        if results.floors.isEmpty {
                            VStack(spacing: 8) {
                                Text("No matching items").foregroundStyle(.secondary)
                                Button("Clear Filters") { model.browser = ScoutBrowserState() }
                            }.frame(maxWidth: .infinity).padding(.top, 45)
                        }
                        ForEach(results.floors) { floor in
                            section(floor, world: world, maps: inventory.maps, proxy: proxy)
                        }
                    }
                }
                .coordinateSpace(name: "scout-manifest")
                .background(GeometryReader { geometry in
                    Color.clear.preference(key: ScoutViewportHeight.self, value: geometry.size.height)
                })
                .onPreferenceChange(ScoutViewportHeight.self) {
                    scrollState.viewportHeight = $0
                    updateVisibleMaps()
                }
                .onPreferenceChange(ScoutHeaderHeights.self) { heights in
                    scrollState.headerHeights = heights
                    scrollState.updatePinnedHeader()
                }
                .onPreferenceChange(ScoutFloorFrames.self) { frames in
                    scrollState.floorFrames = frames
                    scrollState.updatePinnedHeader()
                    updateVisibleMaps()
                    // Scroll after layout, never re-enter layout from a
                    // geometry preference callback.
                    if scrollState.pendingAnchor != nil {
                        DispatchQueue.main.async { restoreAnchor(in: world, using: proxy) }
                    }
                }
                .onChange(of: world.seed) {
                    scrollState.pendingAnchor = nil
                    proxy.scrollTo("start", anchor: .top)
                }
                .onChange(of: model.browser.filter) { resetNavigation(proxy) }
                .onChange(of: model.browser.matchesOnly) { resetNavigation(proxy) }
                .task(id: world.selectedTrinket) {
                    // An effect-only change may leave every frame identical,
                    // so no preference callback arrives. Consume that anchor
                    // after layout rather than on the user's next scroll.
                    try? await Task.sleep(for: .milliseconds(50))
                    guard !Task.isCancelled else { return }
                    restoreAnchor(in: world, using: proxy)
                }
                Divider()
                ScoutFooter(state: $model.browser, results: results, move: move)
            }
        }
    }

    private func updateVisibleMaps() {
        let visible = Set(scrollState.floorFrames.filter {
            $0.value.maxY > 0 && $0.value.minY < scrollState.viewportHeight
        }.keys)
        if visibleMapDepths != visible { visibleMapDepths = visible }
    }

    private func restoreAnchor(in world: ScoutWorld, using proxy: ScrollViewProxy) {
        guard let anchor = scrollState.pendingAnchor, anchor.seed == world.seed,
              anchor.trinket == world.selectedTrinket,
              let frame = scrollState.floorFrames[anchor.depth], scrollState.viewportHeight > 0 else { return }
        scrollState.pendingAnchor = nil
        let distance = scrollState.viewportHeight - frame.height
        let alignment = abs(distance) > 1 ? anchor.offset / distance : 0
        var transaction = Transaction(); transaction.disablesAnimations = true
        withTransaction(transaction) { proxy.scrollTo(anchor.depth, anchor: UnitPoint(x: 0, y: alignment)) }
    }

}

private extension SeedDetailView {
    func section(_ floor: ScoutInventory.Floor, world: ScoutWorld, maps: [Int], proxy: ScrollViewProxy) -> some View {
        let depth = floor.id
        let open = model.openMapDepth == depth
        let show: () -> Void = {
            if !open { model.toggleMap(depth) }
            DispatchQueue.main.async { proxy.scrollTo(depth, anchor: .top) }
        }
        return VStack(alignment: .leading, spacing: 0) {
            ScoutMovingHeader(floor: floor, state: scrollState.headerOffset(for: depth), mapOpen: open) {
                if open { model.toggleMap(depth) } else { show() }
            }
            .background(GeometryReader { geometry in
                Color.clear.preference(key: ScoutHeaderHeights.self, value: [depth: geometry.size.height])
            })
            .zIndex(1)
            if open && floor.mapAvailable {
                LevelMapView(world: world, depth: depth, floors: maps, challenges: model.renderedChallenges,
                             active: visibleMapDepths.contains(depth), changingTrinket: model.loading,
                             onSelectTrinket: selectTrinket)
                    .padding(.horizontal, 11)
            }
            ForEach(floor.rows) { row in
                ScoutItemRow(row: row, world: world, selected: model.browser.selection == row.id,
                             expanded: model.browser.detail == row.id, loading: model.loading,
                             select: {
                                 model.browser.choose(row.id)
                                 if model.browser.detail == row.id {
                                     DispatchQueue.main.async { proxy.scrollTo(row.id, anchor: .center) }
                                 }
                             }, showMap: floor.mapAvailable ? show : nil,
                             applyTrinket: selectTrinket)
                    .id(row.id)
            }
        }
        .id(depth)
        .background(GeometryReader { geometry in
            Color.clear.preference(key: ScoutFloorFrames.self,
                                   value: [depth: geometry.frame(in: .named("scout-manifest"))])
        })
    }
}
