import SeedSeekerKit
import SwiftUI

struct SeedDetailView: View {
    @Bindable var model: ScoutViewModel
    let onScoutSeed: (String) -> Void
    let resultPosition: ResultPosition?
    let onNavigateResult: (Int) -> Void
    let onLibrary: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    @State private var scrollState = ScoutScrollState()
    @State private var trinketReveal = ScoutTrinketReveal()
    @State private var visibleMapDepths: Set<Int> = [1]
    @State private var showSeedInfo = false
    @State private var copied = false

    private func selectTrinket(_ id: String) {
        guard let world = model.world, !model.loading else { return }
        let selected = world.selectedTrinket == id ? nil : id
        if let floor = scrollState.floorFrames.sorted(by: { $0.key < $1.key }).first(where: { $0.value.maxY > 0 }) {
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
            if let world = model.world {
                manifest(world)
            } else {
                VStack(spacing: 16) {
                    Moonrise().frame(maxWidth: 620).frame(height: 148)
                        .clipShape(RoundedRectangle(cornerRadius: 14))
                    Text(model.loading ? "Scouting…" : "Explore a seed").font(.title2.bold())
                    if model.loading { ProgressView().controlSize(.small) }
                    else {
                        Text("Choose a result or enter a seed above to see its floors.")
                            .foregroundStyle(.secondary).multilineTextAlignment(.center)
                    }
                }
                .padding(24).frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .sheet(isPresented: $showSeedInfo) {
            if let world = model.world, let mappings = world.itemMappings {
                SeedInfoView(seed: world.seed, mappings: mappings)
            }
        }
        .onChange(of: model.world?.seed) { _, _ in showSeedInfo = false }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 12) {
                Button("Explore", systemImage: "chevron.left", action: onLibrary)
                    .help("Return to seed scouting and presets")
                    .buttonStyle(.link).keyboardShortcut("[")
                Spacer()
                if let world = model.world {
                    if world.itemMappings != nil {
                        Button("Info", systemImage: "info.circle") { showSeedInfo = true }
                            .help("Potion colors, scroll runes and ring gems")
                    }
                    Button(copied ? "Copied" : "Copy seed", systemImage: copied ? "checkmark" : "doc.on.doc") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(world.seed, forType: .string)
                        copied = true
                    }
                    .task(id: copied) {
                        guard copied else { return }
                        do { try await Task.sleep(for: .seconds(1.5)) } catch { return }
                        copied = false
                    }
                    .onChange(of: world.seed) { copied = false }
                    .help("Copy \(world.seed)")
                }
            }
            SeedEntry(model: model, onScout: onScoutSeed)
            if resultPosition != nil || model.world?.trinketOrder.isEmpty == false {
                HStack(spacing: 6) {
                    if let position = resultPosition {
                        Button { onNavigateResult(-1) } label: { Image(systemName: "chevron.left") }
                            .buttonStyle(.borderless).disabled(position.index == 0)
                            .accessibilityLabel("Previous result")
                            .help("Scout the previous search result (K)")
                        Text("Result \(position.index + 1) of \(position.total)")
                            .font(.caption).monospacedDigit().foregroundStyle(.secondary)
                        Button { onNavigateResult(1) } label: { Image(systemName: "chevron.right") }
                            .buttonStyle(.borderless).disabled(position.index + 1 >= position.total)
                            .accessibilityLabel("Next result")
                            .help("Scout the next search result (J)")
                    } else if let world = model.world {
                        Text(world.seed).font(.system(.body, design: .monospaced).weight(.semibold))
                        Text("·  Scout").foregroundStyle(.secondary)
                    }
                    Spacer(minLength: 4)
                    ScoutTrinketTools(model: model, reveal: trinketReveal,
                                      hasResult: resultPosition != nil, onSelect: selectTrinket)
                }
            }
        }.padding(.horizontal).padding(.top, 10).padding(.bottom, 8)
    }

    private func manifest(_ world: ScoutWorld) -> some View {
        let byDepth = Dictionary(grouping: Array(world.items.enumerated()), by: { $0.element.depth })
        let scoutedDepths = Set(byDepth.keys).union(world.feelings.keys)
        let prefix = scoutedDepths.max() ?? 0
        let mapDepths = EngineInfo.shared.levelMapDepths.filter { $0 <= prefix }.sorted()
        let depths = scoutedDepths.union(mapDepths).sorted()
        let openMapDepth = model.openMapDepth
        let marks = model.matches
        let matches = marks?.matched ?? []
        let resinDonors = marks?.resinDonors ?? []
        let choices = ScoutChoiceStatus(items: world.items, matched: matches, excluded: marks?.excluded ?? [])
        // Slots, not rows: an "any of these" group counts once.
        let matched = marks?.matchedRequirements ?? 0
        let total = marks?.totalRequirements ?? 0
        return ScrollViewReader { proxy in
            VStack(alignment: .leading, spacing: 0) {
                FloorIndex(world: world, depths: depths, matches: matches, matched: matched, total: total) { depth in
                    withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.23)) {
                        proxy.scrollTo(depth, anchor: .top)
                    }
                }
                ScrollView {
                    // A manifest is bounded and small enough to lay out once.
                    // Lazy sections with variable-height floor groups can loop
                    // in SwiftUI's placement cache while scrolling on macOS.
                    VStack(alignment: .leading, spacing: 0) {
                        if !world.artifactDecks.isEmpty {
                            ArtifactScoutDeck(world: world, matches: marks)
                                .padding(.horizontal).padding(.vertical, 4)
                        }
                        ForEach(depths, id: \.self) { depth in
                            let floorItems = (byDepth[depth] ?? []).filter { $0.element.item.kind != .trinket }
                            VStack(alignment: .leading, spacing: 0) {
                                ScoutMovingHeader(depth: depth, state: scrollState.headerOffset(for: depth), world: world,
                                    mapOpen: openMapDepth == depth, onToggleMap: {
                                        model.toggleMap(depth)
                                    })
                                    .background(GeometryReader { geometry in
                                        Color.clear.preference(key: ScoutHeaderHeights.self,
                                            value: [depth: geometry.size.height])
                                    })
                                    .zIndex(1)
                                VStack(alignment: .leading, spacing: 6) {
                                    if openMapDepth == depth && EngineInfo.shared.levelMapDepths.contains(depth) {
                                        LevelMapView(world: world, depth: depth, floors: mapDepths,
                                            challenges: model.renderedChallenges, active: visibleMapDepths.contains(depth),
                                            changingTrinket: model.loading, onSelectTrinket: selectTrinket)
                                            // The Expand control sits over black in both appearances.
                                            .tint(Color(rgb: 0x886ee5))
                                    }
                                    if let catalyst = byDepth[depth]?.first(where: { $0.element.item.kind == .trinket })?.element {
                                        TrinketScoutRow(catalyst: catalyst, order: world.trinketOrder,
                                            selectedTrinket: world.selectedTrinket, loading: model.loading, onSelect: selectTrinket,
                                            matchedIDs: Set(world.items.enumerated().filter { matches.contains($0.offset) && $0.element.item.kind == .trinket }.map { $0.element.item.id }),
                                            transmutedTrinkets: model.matches?.transmutedTrinkets ?? [])
                                    }
                                    ForEach(floorItems, id: \.offset) { entry in
                                        ScoutItemRow(item: entry.element, ringGems: world.ringGems, matches: matches.contains(entry.offset),
                                            resinDonor: resinDonors.contains(entry.offset))
                                            .opacity(choices.isDimmed(at: entry.offset, entry.element.accessibility, matched: matches.contains(entry.offset)) ? 0.42 : 1)
                                            .padding(.vertical, 5)
                                        if entry.offset != floorItems.last?.offset { Divider() }
                                    }
                                    if byDepth[depth]?.isEmpty ?? true {
                                        Text("No notable items on this floor.")
                                            .font(.caption).foregroundStyle(.secondary)
                                            .padding(.vertical, 5)
                                    }
                                }
                                .padding(.horizontal)
                                .padding(.vertical, 4)
                            }
                            .id(depth)
                            .background(GeometryReader { geometry in
                                Color.clear.preference(key: ScoutFloorFrames.self,
                                    value: [depth: geometry.frame(in: .named("scout-manifest"))])
                            })
                        }
                    }
                }
                .coordinateSpace(name: "scout-manifest")
                .background(GeometryReader { geometry in Color.clear.preference(key: ScoutViewportHeight.self, value: geometry.size.height) })
                .onPreferenceChange(ScoutViewportHeight.self) {
                    scrollState.viewportHeight = $0
                    updateVisibleMaps()
                }
                .onPreferenceChange(ScoutOfferFrame.self) { frame in
                    let fraction = frame.flatMap { frame -> Double? in
                        guard frame.height > 0 else { return nil }
                        return Double(min(1, max(0, -frame.minY / frame.height)))
                    } ?? 0
                    if trinketReveal.fraction != fraction { trinketReveal.fraction = fraction }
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
                .onChange(of: world.seed) { scrollState.pendingAnchor = nil }
                .task(id: world.selectedTrinket) {
                    // An effect-only change may leave every frame identical,
                    // so no preference callback arrives. Consume that anchor
                    // after layout rather than on the user's next scroll.
                    try? await Task.sleep(for: .milliseconds(50))
                    guard !Task.isCancelled else { return }
                    restoreAnchor(in: world, using: proxy)
                }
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
