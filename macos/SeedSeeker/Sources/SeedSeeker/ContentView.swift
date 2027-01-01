// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI
import UniformTypeIdentifiers

enum WorkspaceTab: Hashable { case finder, community }

struct ContentView: View {
    static let minimumSize = CGSize(width: 990, height: 530)
    static let initialSize = CGSize(width: 1080, height: 600)

    let cluster: ClusterSession
    @Environment(\.openWindow) private var openWindow
    @State var workspaceTab: WorkspaceTab = .finder
    @AppStorage("savedQuery") private var savedQueryJSON = ""
    @AppStorage("savedPresets") var savedPresetsJSON = ""
    @AppStorage("challenges") private var challenges = 0
    @State var draft = SavedQuery()
    @State private var restored = false
    @State var userPresets: [QueryPreset] = []
    @State var controller: SearchController
    @State private var scout: ScoutViewModel
    @State var showLibrary = false
    @State var pins = ResultPins()
    @State private var previousDraft: SavedQuery?
    @State private var showingAbout = false
    @State private var resultKeyMonitor: Any?
    @State private var hostWindow: NSWindow?
    @State var exportDocument: ResultsFileDocument?
    @State var showingImporter = false
    @State var showingShortcuts = false
    @State var showingShare = false
    @State var confirmClear = false
    @State var transferError: String?
    @State private var pendingLink: URL?
    @State var copied: CopiedQuery?
    @State var copiedReset: Task<Void, Never>?

    init(cluster: ClusterSession, controller: SearchController? = nil, scout: ScoutViewModel = .init()) {
        self.cluster = cluster
        _controller = State(initialValue: controller ?? SearchController(gpu: .shared, cluster: cluster))
        _scout = State(initialValue: scout)
    }

    func openEnvironments() { openWindow(id: "environments") }

    private var hasResultsPane: Bool { controller.isRunning || controller.canClearResults }
    private var hasSession: Bool { hasResultsPane || scout.world != nil || scout.loading }

    var body: some View {
        VStack(spacing: 0) {
            if workspaceTab == .community {
                CommunityView(cluster: cluster, onOpenEnvironments: openEnvironments)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                HSplitView {
                    QueryView(query: $draft, userPresets: userPresets, onApplyPreset: load,
                              onSavePreset: savePreset, onDeletePreset: deletePreset,
                              controller: controller, onStart: { showLibrary = false },
                              canUndo: previousDraft != nil, undo: undoLoad)
                        .frame(minWidth: 312, idealWidth: 332, maxWidth: 500)
                    workspace
                        .frame(minWidth: 660, maxWidth: .infinity, maxHeight: .infinity)
                        .background(Color.workspace)
                        .layoutPriority(1)
                }
            }
            Divider()
            statusBar
        }
        .tint(Color.seedAccent)
        .toolbar { toolbarItems }
        .focusedSceneValue(\.searchWorkspace, menuActions)
        .sheet(isPresented: $showingShortcuts) { WorkspaceGuide() }
        .sheet(isPresented: $showingShare) {
            ShareQuerySheet(query: draft, resultsQuery: controller.exportQuery, count: controller.results.count)
        }
        .confirmationDialog("Clear this search and its retained seeds?", isPresented: $confirmClear, titleVisibility: .visible) {
            Button("Clear Results", role: .destructive) {
                controller.clearResults()
                pins = ResultPins()
            }.disabled(!controller.canClearResults)
        } message: {
            Text("The next search starts from scratch. Your builder settings and saved presets stay here.")
        }
        .sheet(isPresented: $showingAbout) { AboutView() }
        .fileExporter(
            isPresented: Binding(
                get: { exportDocument != nil },
                set: { if !$0 { exportDocument = nil } }),
            document: exportDocument,
            contentType: .json,
            defaultFilename: ResultsExport.suggestedFileName
        ) { result in
            if case .failure(let error) = result {
                transferError = "Export failed: \(error.localizedDescription)"
            }
        }
        .fileImporter(isPresented: $showingImporter, allowedContentTypes: [.json]) { result in
            switch result {
            case .success(let url): importResults(from: url)
            case .failure(let error): transferError = "Couldn’t open the file. " + error.localizedDescription
            }
        }
        .onOpenURL { url in
            // On a cold launch the URL can arrive before .onAppear has
            // restored the saved query; applying it then would be clobbered
            // by the restore, so it waits its turn.
            if restored { openQueryLink(url) } else { pendingLink = url }
        }
        .alert("Seed Seeker", isPresented: Binding(
            get: { transferError != nil },
            set: { if !$0 { transferError = nil } })
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(transferError ?? "")
        }
        .frame(minWidth: Self.minimumSize.width, minHeight: Self.minimumSize.height)
        .background(WindowAccessor(window: $hostWindow))
        .modifier(CancelFindOnClose(window: hostWindow, controller: controller))
        .onAppear {
            installResultKeyNavigation()
            guard !restored else { return }
            restored = true
            draft = Self.restoredQuery(savedQueryJSON, challenges: challenges)
            userPresets = PresetPersistence.decode(savedPresetsJSON)
            if let link = pendingLink { pendingLink = nil; openQueryLink(link) }
        }
        .onDisappear {
            if let monitor = resultKeyMonitor { NSEvent.removeMonitor(monitor); resultKeyMonitor = nil }
        }
        .onChange(of: draft) {
            if restored { savedQueryJSON = QueryPersistence.encode(draft) ?? "" }
        }
        .onChange(of: challenges) { draft.challenges = challenges }
        .onChange(of: controller.results.first?.seed) { _, first in
            // Preview the first hit only while the scout is untouched.
            if let first, scout.input.isEmpty, scout.world == nil, !scout.loading,
               controller.selectedSeed == nil, workspaceTab == .finder, !showLibrary {
                scoutResult(first)
            }
        }
        .onChange(of: controller.selectedSeed) { _, seed in
            if let seed, seed != scout.requestedSeed { scoutResult(seed) }
        }
    }

    @ViewBuilder private var workspace: some View {
        if showLibrary || !hasSession {
            PresetLibrary(model: scout, presets: userPresets, draft: draft, onApply: load,
                          onScout: scoutResult, canReturn: hasSession, onReturn: { showLibrary = false }, onDelete: deletePreset)
        } else if hasResultsPane {
            HSplitView {
                ResultsView(controller: controller, pins: $pins, scout: scoutResult)
                    .frame(minWidth: 221, idealWidth: 240, maxWidth: 390)
                detail.frame(minWidth: 428).layoutPriority(1)
            }
        } else {
            detail
        }
    }

    private var detail: some View {
        SeedDetailView(model: scout, onScoutSeed: scoutResult, resultPosition: resultPosition,
                       onNavigateResult: { _ = navigateResult($0) }, onLibrary: { showLibrary = true })
    }

    private var statusBar: some View {
        HStack(spacing: 8) {
            Button { showingAbout = true } label: {
                Label("Shattered Pixel Dungeon v\(EngineInfo.shared.shpdVersion)",
                      systemImage: "info.circle")
            }
            .buttonStyle(.plain)
            .help("Item artwork attribution and license")
            Spacer(minLength: 8)
            if workspaceTab == .finder, let text = statusBarText { Text(text).lineLimit(1) }
            Spacer(minLength: 8)
            Button(cluster.finderTitle ?? "Environments", systemImage: "network") {
                openWindow(id: "environments")
            }
            .buttonStyle(.borderless)
            .layoutPriority(1)
            .help("Control a distributed search or help another device")
        }
        .font(.callout).foregroundStyle(.secondary)
        .padding(.horizontal, 12).frame(height: 25)
        .background(Color.inspector)
    }

    /// Global challenge settings take precedence over a per-window snapshot.
    static func restoredQuery(_ text: String, challenges: Int) -> SavedQuery {
        var query = QueryPersistence.decode(text).loadedForBoard()
        query.challenges = challenges
        return query
    }

    private func load(_ preset: QueryPreset) {
        apply(preset.query)
    }

    func apply(_ saved: SavedQuery) {
        let next = saved.loadedForBoard()
        if draft != next { previousDraft = draft }
        draft = next
        challenges = next.challenges
        workspaceTab = .finder
    }

    private func undoLoad() {
        guard let previousDraft else { return }
        draft = previousDraft
        challenges = previousDraft.challenges
        self.previousDraft = nil
    }

    private var statusBarText: String? {
        var parts: [String] = []
        if let kept = controller.refinedKept, let of = controller.refinedOf {
            parts.append("Refined: kept \(kept) of \(of) previous seed\(of == 1 ? "" : "s")")
        }
        // Only a concluded run announces the cap: while an accumulating scan
        // runs, a full display is the expected state, not news.
        if controller.reachedResultCap && !controller.isRunning { parts.append("Result limit reached (1,024 seeds).") }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// Where the scouted seed sits in the search results, or nil when it did
    /// not come from one (hand-entered seed, or no search yet).
    private var resultPosition: ResultPosition? {
        let seeds = pins.ordered(controller.results).map(\.seed)
        guard let index = ResultNavigation.position(of: scout.requestedSeed, in: seeds) else { return nil }
        return ResultPosition(index: index, total: seeds.count)
    }

    private func scoutResult(_ seed: String) {
        let saved = controller.results.first { $0.seed == seed }
        showLibrary = false
        controller.selectedSeed = saved?.seed
        let query = saved.flatMap { _ in controller.exportQuery }.flatMap { try? $0.searchRequest() } ?? (try? draft.searchRequest())
        scout.scout(seed, challenges: query?.challenges ?? challenges, query: query,
                    trinket: saved.map { $0.selectedTrinket ?? "none" })
    }

    private func navigateResult(_ offset: Int) -> Bool {
        guard let next = ResultNavigation.seed(from: scout.requestedSeed,
                                               in: pins.ordered(controller.results).map(\.seed),
                                               offset: offset) else { return false }
        scoutResult(next)
        return true
    }

    /// J (next) and K (previous) walk the search results while scouting, and
    /// holding either key keeps walking at the system key-repeat rate.
    /// A plain-key `.keyboardShortcut` would steal the letters from text
    /// fields, so a local monitor is used instead. It only acts for its own
    /// window (each window of the group installs one), and passes the event
    /// through while a sheet is presented, while a text view is typing, or
    /// when navigation has nowhere to go.
    private func installResultKeyNavigation() {
        guard resultKeyMonitor == nil else { return }
        resultKeyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            guard workspaceTab == .finder, !showLibrary, let window = hostWindow, event.window === window, window.attachedSheet == nil,
                  event.modifierFlags.intersection([.command, .option, .control]).isEmpty,
                  !(window.firstResponder is NSText)
            else { return event }
            // Match the letter (mnemonic) or the physical key (keycodes 38/40),
            // so the shortcut works on layouts without Latin letters.
            let key = event.charactersIgnoringModifiers?.lowercased()
            let offset: Int
            if key == "j" || event.keyCode == 38 {
                offset = 1
            } else if key == "k" || event.keyCode == 40 {
                offset = -1
            } else {
                return event
            }
            // A repeat arriving while a scout is still in flight is dropped
            // rather than queued, so a held key paces itself to the engine
            // instead of running the list away from the manifest. It stays
            // swallowed: the key is mid-navigation, not unhandled.
            if event.isARepeat && scout.loading { return nil }
            return navigateResult(offset) ? nil : event
        }
    }

}
