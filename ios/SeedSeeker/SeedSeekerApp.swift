// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UniformTypeIdentifiers
import UIKit

enum AppTheme {
    static let background = Color(red: 27/255, green: 29/255, blue: 35/255)
    static let surface = Color(red: 35/255, green: 38/255, blue: 47/255)
    static let raised = Color(red: 38/255, green: 42/255, blue: 51/255)
    static let accent = Color(red: 86/255, green: 189/255, blue: 82/255)
    static let upgrade = Color(red: 131/255, green: 252/255, blue: 100/255)
    static let softGreen = Color(red: 110/255, green: 201/255, blue: 143/255)
    static let seed = Color(red: 1, green: 1, blue: 85/255)
    static let teal = Color(red: 88/255, green: 194/255, blue: 180/255)
}

@main
struct SeedSeekerApp: App {
    @State private var model = AppModel()

    init() {
        // Applies the saved GPU setting before the root view's task can resume
        // an interrupted search. Nothing touches the GPU until a search starts
        // or the search settings open.
        GpuController.shared.configure()
    }

    var body: some Scene {
        WindowGroup {
            SeedSeekerRootView(model: model)
                .tint(AppTheme.accent)
                .preferredColorScheme(.dark)
        }
    }
}

enum AppTab: Hashable { case finder, scout, community }
enum AppSheet: String, Identifiable {
    case settings, searchSettings, about, presets, clipboardImport, environments
    var id: String { rawValue }
}

@MainActor @Observable
final class AppModel {
    var query: SavedQuery {
        didSet {
            if let text = QueryPersistence.encode(query) { defaults.set(text, forKey: "savedQuery") }
            showResults = false
        }
    }
    var presets: [QueryPreset] {
        didSet {
            if let text = PresetPersistence.encode(presets) { defaults.set(text, forKey: "savedPresets") }
        }
    }
    let controller: SearchController
    let gpu: GpuController
    let backgroundSearch: BackgroundSearch
    let cluster = ClusterSession(deviceName: UIDevice.current.model)
    let scout = ScoutModel()
    let analyze: AnalyzeModel
    var tab: AppTab = .finder
    var showResults = false
    var sheet: AppSheet?
    var importNotice: String?
    var alertTitle = "Results transfer"
    var alertMessage: String?
    var sharedLink: SharePayload?
    /// Briefly true after "Copy search", so the menu confirms in place.
    var searchCopied = false
    private var searchCopiedReset: Task<Void, Never>?
    var exportDocument: ResultsDocument?
    var showingImporter = false
    static let scoutUsesAnalyzeBetaKey = "scoutUsesAnalyzeBeta"

    /// Classic Scout still opens Analyze for a screenshot handoff until the
    /// scan sheet is gone and no Analyze sessions remain.
    var forceScoutAnalyze = false
    private let defaults: UserDefaults

    var usesScoutAnalyzeBeta: Bool {
        (defaults.object(forKey: Self.scoutUsesAnalyzeBetaKey) as? Bool) ?? true
    }

    init(defaults: UserDefaults = .standard, checkpointURL: URL? = nil, gpu: GpuController = .shared,
         engine: any SeedFinderEngine = ProductionSeedFinderEngine()) {
        self.defaults = defaults
        self.gpu = gpu
        analyze = AnalyzeModel(defaults: defaults, restoreSaved: true)
        let checkpoint = checkpointURL ?? URL.applicationSupportDirectory
            .appendingPathComponent("SeedSeeker", isDirectory: true)
            .appendingPathComponent("search.json")
        controller = SearchController(engine: engine, checkpointURL: checkpoint, gpu: gpu, cluster: cluster)
        backgroundSearch = BackgroundSearch(controller: controller, gpu: gpu, cluster: cluster)
        if let saved = defaults.string(forKey: "savedQuery") {
            query = QueryPersistence.decode(saved).loadedForBoard()
        } else {
            query = SavedQuery(requirements: [try! ItemRequirement(key: 1,
                item: ItemCatalog.findById("wand_fireblast"), upgrade: 3, kind: .wand)])
        }
        // The interrupted search's own list, exactly as it was searched so it
        // resumes; only its keys are renumbered, which no document carries.
        if let pending = controller.pendingQuery { query = pending.withKeysInOrder() }
        presets = PresetPersistence.decode(defaults.string(forKey: "savedPresets") ?? "")
        showResults = controller.hasPendingSearch || !controller.results.isEmpty
    }

    var request: SearchRequest? { try? query.searchRequest() }
    var validationMessage: String? { AndroidCopy.validationMessage(for: query) }
    /// Search starts once the query builds and nothing — a query setting or
    /// a problem the shared core finds with the requirements — stands in the way.
    var canSearch: Bool { request != nil && validationMessage == nil }

    func search() {
        guard canSearch, controller.canStart, let request else { return }
        importNotice = nil
        controller.start(request, workers: defaults.integer(forKey: WorkerPersistence.defaultsKey))
        if !cluster.isDistributed { backgroundSearch.start() }
        showResults = true
    }

    func scoutResult(_ seed: String) {
        let result = controller.results.first { $0.seed == seed }
        let request = result == nil ? self.request : (try? controller.exportQuery?.searchRequest()) ?? self.request
        controller.selectedSeed = seed
        tab = .scout
        if usesScoutAnalyzeBeta {
            let challenges = request?.challenges ?? query.challenges
            let challengeNames = EngineInfo.shared.challengeNames
                .filter { challenges & $0.key != 0 }
                .map(\.value)
                .sorted()
            let queryJSON = request.flatMap { try? QueryDocument.encode($0) }
            let trinket = result.map { $0.selectedTrinket ?? "none" }
            analyze.openResult(
                seed: seed,
                challenges: challengeNames,
                trinket: trinket,
                queryJSON: queryJSON
            )
            return
        }
        forceScoutAnalyze = false
        scout.scout(seed: seed, query: request, result: result, challenges: query.challenges)
    }

    func share() {
        do { sharedLink = SharePayload(text: try DeepLink.encodeLink(for: query)) }
        catch {
            // A list the shared core finds a problem with says which, in its
            // words; anything else keeps the share's own wording.
            showError(query.board.problems.first?.message ?? AndroidCopy.shareError(error), title: "Shared search")
        }
    }

    /// Copies the query as its JSON document, which the CLI reads and
    /// "Import from clipboard" accepts back.
    func copySearch() {
        do {
            UIPasteboard.general.string = try ResultsExport.queryDocument(for: query)
            searchCopied = true
            searchCopiedReset?.cancel()
            searchCopiedReset = Task { @MainActor in
                try? await Task.sleep(for: .seconds(1.4))
                guard !Task.isCancelled else { return }
                searchCopied = false
            }
        } catch {
            showError(query.board.problems.first?.message ?? "This search could not be copied.", title: "Copy search")
        }
    }

    /// `allowPasteboard` is only for Share Extension handoff via
    /// `seedseeker://analyze-screenshot`; cold start must not steal unrelated clips.
    func consumePendingScreenshot(allowPasteboard: Bool = false) {
        if let pendingSeed = ScreenshotInbox.takePendingSeed() {
            openAnalyzeSeed(pendingSeed)
            return
        }
        if let pending = ScreenshotInbox.takePendingScreenshot() {
            openScreenshot(pending.image, autoAnalyzeSingle: pending.autoAnalyzeSingle)
            return
        }
        if allowPasteboard, let image = UIPasteboard.general.image {
            openScreenshot(image, autoAnalyzeSingle: true)
        }
    }

    func endScoutAnalyzeHandoffIfIdle() {
        guard forceScoutAnalyze else { return }
        if analyze.screenshotScan == nil && analyze.sessions.isEmpty {
            forceScoutAnalyze = false
        }
    }

    func openScreenshot(_ image: UIImage, autoAnalyzeSingle: Bool = false) {
        tab = .scout
        if !usesScoutAnalyzeBeta {
            forceScoutAnalyze = true
        }
        analyze.beginScreenshot(image, autoAnalyzeSingle: autoAnalyzeSingle)
    }

    func openAnalyzeSeed(_ seed: String) {
        tab = .scout
        if !usesScoutAnalyzeBeta {
            forceScoutAnalyze = true
        }
        analyze.open(seeds: [seed])
    }

    func open(_ url: URL) {
        if url.isFileURL {
            if isImageURL(url) {
                openImageFile(url)
                return
            }
            importFile(url)
            return
        }
        if url.scheme?.lowercased() == DeepLink.scheme,
           url.host?.lowercased() == "analyze-screenshot" {
            consumePendingScreenshot(allowPasteboard: true)
            return
        }
        if let seedLink = AnalyzeSeedLink.parse(url) {
            tab = .scout
            if !usesScoutAnalyzeBeta {
                forceScoutAnalyze = true
            }
            analyze.openLink(seedLink)
            return
        }
        guard url.scheme?.lowercased() == DeepLink.scheme || url.fragment?.hasPrefix("q=") == true
                || URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?.contains(where: { $0.name == "q" }) == true
        else { return }
        guard !controller.isRunning else {
            showError("Stop the search before opening a shared search.", title: "Shared search"); return
        }
        do {
            query = try DeepLink.decode(url.absoluteString).loadedForBoard()
            controller.clearDisplayedResults()
            importNotice = "Loaded shared search"
            tab = .finder
        } catch { showError(AndroidCopy.linkError(error), title: "Shared search") }
    }

    func importClipboard(_ text: String) {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            showError("The clipboard has no text. Copy results JSON and try again."); return
        }
        importText(text, source: "clipboard")
    }

    func importFile(_ url: URL) {
        importResults(source: "file") {
            let access = url.startAccessingSecurityScopedResource()
            defer { if access { url.stopAccessingSecurityScopedResource() } }
            guard let handle = try? FileHandle(forReadingFrom: url) else {
                throw ResultsExportError("Could not read the selected file.")
            }
            defer { try? handle.close() }
            let limit = EngineInfo.shared.resultsFileMaxBytes + 1
            var data = Data()
            while data.count < limit {
                guard let chunk = try handle.read(upToCount: min(65_536, limit - data.count)), !chunk.isEmpty else { break }
                data.append(chunk)
            }
            return String(decoding: data, as: UTF8.self)
        }
    }

    func importText(_ text: String, source: String) {
        importResults(source: source) { text }
    }

    private func importResults(source: String, read: @escaping @Sendable () throws -> String) {
        guard !controller.isRunning else {
            showError("Stop the search before importing results."); return
        }
        Task {
          do {
            let imported = try await Task.detached {
                try ResultsExport.decode(read())
            }.value
            guard !controller.isRunning else {
                showError("Stop the search before importing results."); return
            }
            query = imported.query.loadedForBoard()
            // A copied search restores the query alone, as a shared link does.
            if imported.bareQuery {
                controller.clearDisplayedResults()
                importNotice = "Loaded search from \(source)"
                tab = .finder
                return
            }
            controller.loadImported(seeds: imported.seeds, dropped: imported.dropped,
                                    query: imported.query, trinkets: imported.trinkets)
            var notice = "Imported \(imported.seeds.count) seed\(imported.seeds.count == 1 ? "" : "s") from \(source)"
            if imported.dropped > 0 {
                notice += " · \(imported.dropped) duplicate or over-limit entr\(imported.dropped == 1 ? "y" : "ies") dropped"
            }
            if let version = imported.shpdVersion, version != EngineInfo.shared.shpdVersion {
                notice += " · made for Shattered Pixel Dungeon v\(version); this app targets v\(EngineInfo.shared.shpdVersion), so seeds may generate differently"
            }
            importNotice = notice
            showResults = true
            tab = .finder
          } catch { showError(AndroidCopy.importError(error, source: source)) }
        }
    }

    func export() {
        guard let query = controller.exportQuery, !controller.results.isEmpty else {
            showError("Run a search first — there are no results to export yet."); return
        }
        let text = ResultsExport.encode(query, seeds: controller.results.map(\.seed),
            appVersion: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "1.0",
            trinkets: controller.results.map(\.selectedTrinket))
        guard !text.isEmpty else { showError("This search could not be shared."); return }
        exportDocument = ResultsDocument(text: text)
    }

    func showError(_ message: String, title: String = "Results transfer") {
        alertTitle = title; alertMessage = message
    }

    private func isImageURL(_ url: URL) -> Bool {
        let ext = url.pathExtension.lowercased()
        return ["png", "jpg", "jpeg", "heic", "webp"].contains(ext)
    }

    private func openImageFile(_ url: URL) {
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        guard let data = try? Data(contentsOf: url), let image = UIImage(data: data) else {
            tab = .scout
            if !usesScoutAnalyzeBeta {
                forceScoutAnalyze = true
            }
            analyze.showScreenshotLoadError()
            return
        }
        openScreenshot(image)
    }
}

struct SeedSeekerRootView: View {
    @Bindable var model: AppModel
    @Environment(\.scenePhase) private var scenePhase
    @AppStorage(AppModel.scoutUsesAnalyzeBetaKey) private var scoutUsesAnalyzeBeta = true
    @State private var pastedResults: String?
    @Namespace private var sheetZoom

    private var showScoutAnalyze: Bool { scoutUsesAnalyzeBeta || model.forceScoutAnalyze }
    private var scoutTabTitle: String { showScoutAnalyze ? "Analyze" : "Scout" }
    private var analyzeHandoffIdle: Bool {
        model.analyze.screenshotScan == nil && model.analyze.sessions.isEmpty
    }

    var body: some View {
        TabView(selection: $model.tab) {
            Tab("Finder", systemImage: "magnifyingglass", value: AppTab.finder) {
                NavigationStack {
                    FinderView(model: model, sheetZoom: sheetZoom)
                        .navigationTitle("Seed Seeker")
                        .navigationBarTitleDisplayMode(.inline)
                }
            }
            Tab(scoutTabTitle, systemImage: "mappin.and.ellipse", value: AppTab.scout) {
                NavigationStack {
                    Group {
                        if showScoutAnalyze {
                            AnalyzeWorkspace(
                                model: model.analyze,
                                results: model.controller.results,
                                onSelectResult: model.scoutResult
                            )
                        } else {
                            ScoutView(model: model.scout, query: model.query,
                                      results: model.controller.results, onSelectResult: model.scoutResult)
                        }
                    }
                    .navigationTitle(scoutTabTitle)
                    .navigationBarTitleDisplayMode(.inline)
                    .toolbar {
                        ToolbarItem(placement: .topBarTrailing) {
                            Button("Settings", systemImage: "gearshape") { model.sheet = .settings }
                        }
                        .matchedTransitionSource(id: "settings-scout", in: sheetZoom)
                        ToolbarItem(placement: .topBarTrailing) {
                            Button("About and licenses", systemImage: "info.circle") { model.sheet = .about }
                        }
                        .matchedTransitionSource(id: "about-scout", in: sheetZoom)
                    }
                }
            }
            Tab("Community", systemImage: "person.3", value: AppTab.community) {
                NavigationStack {
                    CommunityView(cluster: model.cluster, onOpenEnvironments: { model.sheet = .environments })
                        .navigationTitle("Community")
                        .navigationBarTitleDisplayMode(.inline)
                        .toolbar {
                            ToolbarItem(placement: .topBarTrailing) {
                                Button("Settings", systemImage: "gearshape") { model.sheet = .settings }
                            }
                            .matchedTransitionSource(id: "settings-community", in: sheetZoom)
                            ToolbarItem(placement: .topBarTrailing) {
                                Button("About and licenses", systemImage: "info.circle") { model.sheet = .about }
                            }
                            .matchedTransitionSource(id: "about-community", in: sheetZoom)
                        }
                }
            }
        }
        .onChange(of: scoutUsesAnalyzeBeta) { _, _ in
            model.forceScoutAnalyze = false
        }
        .onChange(of: analyzeHandoffIdle) { _, idle in
            if idle { model.endScoutAnalyzeHandoffIfIdle() }
        }
        // A search keeps running while its seeds are scouted. Its status rides
        // above the tab bar there and folds inline when the bar minimizes.
        // tabViewBottomAccessory(isEnabled:) needs iOS 26.1; 26.0 keeps the bar.
        .modifier(ScoutSearchAccessory(enabled: model.controller.isRunning && model.tab == .scout,
                                       model: model))
        // The Finder's action floats above the bar, so only the Scout's long
        // floor list lets the bar shrink away.
        .tabBarMinimizeBehavior(model.tab == .scout ? .onScrollDown : .never)
        .sheet(item: $model.sheet, onDismiss: {
            // Present any import error after the paste sheet has dismissed.
            guard let text = pastedResults else { return }
            pastedResults = nil
            model.importClipboard(text)
        }) { destination in
            Group {
                switch destination {
                case .settings: AppSettingsView()
                case .searchSettings:
                    SearchSettingsView(query: $model.query, controller: model.controller, gpu: model.gpu,
                                       enabled: !model.controller.isRunning,
                                       challengesEnabled: !model.scout.loading)
                case .about: AboutView()
                case .environments:
                    NavigationStack {
                        EnvironmentsView(session: model.cluster)
                            .navigationTitle("Environments")
                            .navigationBarTitleDisplayMode(.inline)
                            .toolbar {
                                ToolbarItem(placement: .cancellationAction) {
                                    Button("Close") { model.sheet = nil }
                                }
                            }
                    }
                case .presets: PresetsView(query: $model.query, presets: $model.presets)
                case .clipboardImport:
                    ClipboardImportView { text in
                        pastedResults = text
                        model.sheet = nil
                    }
                }
            }
            .navigationTransition(.zoom(sourceID: zoomSource(destination), in: sheetZoom))
        }
        .sheet(item: $model.sharedLink) { payload in ShareSheet(items: [payload.text]) }
        .fileImporter(isPresented: $model.showingImporter, allowedContentTypes: [.json, .plainText]) { result in
            if case .success(let url) = result { model.importFile(url) }
        }
        .fileExporter(isPresented: Binding(get: { model.exportDocument != nil }, set: { if !$0 { model.exportDocument = nil } }),
            document: model.exportDocument, contentType: .json, defaultFilename: ResultsExport.suggestedFileName) { result in
            if case .failure(let error) = result { model.showError("Export failed: \(error.localizedDescription)") }
        }
        .alert(model.alertTitle, isPresented: Binding(get: { model.alertMessage != nil }, set: { if !$0 { model.alertMessage = nil } })) {
            Button("OK", role: .cancel) { model.alertMessage = nil }
        } message: { Text(model.alertMessage ?? "") }
        .onOpenURL(perform: model.open)
        .onContinueUserActivity(NSUserActivityTypeBrowsingWeb) { activity in
            if let url = activity.webpageURL { model.open(url) }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.willTerminateNotification)) { _ in
            model.cluster.enterBackground()
        }
        .onReceive(NotificationCenter.default.publisher(for: .seedSeekerPendingScreenshot)) { _ in
            model.consumePendingScreenshot()
        }
        .task {
            model.backgroundSearch.didBecomeActive()
            model.consumePendingScreenshot()
        }
        .onChange(of: scenePhase) { _, phase in
            if phase == .background { model.backgroundSearch.didEnterBackground() }
            if phase == .active {
                model.backgroundSearch.didBecomeActive()
                model.consumePendingScreenshot()
            }
        }
    }

    /// Each sheet grows out of the glass control that opened it. Menu
    /// commands grow from the menu's own button.
    private func zoomSource(_ sheet: AppSheet) -> String {
        switch sheet {
        case .settings: "settings-\(model.tab)"
        case .about:
            switch model.tab {
            case .scout: "about-scout"
            case .community: "about-community"
            case .finder: "more-finder"
            }
        case .clipboardImport: "more-finder"
        case .environments: model.cluster.finderTitle == nil ? "more-finder" : "cluster-finder"
        case .searchSettings: "search-settings"
        case .presets: "presets"
        }
    }
}

/// Attaches the Scout search accessory when the OS supports the enabled flag.
private struct ScoutSearchAccessory: ViewModifier {
    let enabled: Bool
    let model: AppModel

    @ViewBuilder
    func body(content: Content) -> some View {
        if #available(iOS 26.1, *) {
            content.tabViewBottomAccessory(isEnabled: enabled) {
                SearchStatusAccessory(model: model)
            }
        } else {
            content
        }
    }
}

/// While a search runs behind the Scout, its progress stays one tap away.
/// Inline beside a minimized tab bar it keeps only the count.
private struct SearchStatusAccessory: View {
    let model: AppModel
    @Environment(\.tabViewBottomAccessoryPlacement) private var placement

    private var controller: SearchController { model.controller }

    var body: some View {
        HStack(spacing: 12) {
            Button {
                model.showResults = true
                model.tab = .finder
            } label: {
                HStack(spacing: 10) {
                    Image(systemName: "sparkle.magnifyingglass")
                        .font(.body.weight(.semibold))
                        .foregroundStyle(AppTheme.accent)
                        .symbolEffect(.breathe, options: .repeating)
                    VStack(alignment: .leading, spacing: 1) {
                        Text("\(controller.foundCount) found")
                            .font(.subheadline.weight(.semibold))
                            .contentTransition(.numericText(value: Double(controller.foundCount)))
                        if placement != .inline {
                            Text("\(NumberFormat.seedRate(controller.seedsPerSecond)) seeds/s · \(NumberFormat.duration(controller.elapsed))")
                                .font(.caption2).foregroundStyle(.secondary)
                        }
                    }
                    .monospacedDigit()
                    .lineLimit(1)
                    Spacer(minLength: 0)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Searching, \(controller.foundCount) found")
            .accessibilityHint("Shows the results")
            Button { model.backgroundSearch.stop() } label: {
                Image(systemName: "stop.fill")
                    .font(.subheadline)
                    .foregroundStyle(.red)
                    .frame(width: 32, height: 32)
                    .contentShape(.circle)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Cancel search")
        }
        .padding(.horizontal, 16)
        .animation(.snappy, value: controller.foundCount)
    }
}

struct ResultsDocument: FileDocument {
    static var readableContentTypes: [UTType] { [.json] }
    var text: String
    init(text: String) { self.text = text }
    init(configuration: ReadConfiguration) throws {
        text = String(decoding: configuration.file.regularFileContents ?? Data(), as: UTF8.self)
    }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: Data(text.utf8))
    }
}

struct SharePayload: Identifiable { let id = UUID(); let text: String }
struct ShareSheet: UIViewControllerRepresentable {
    let items: [Any]
    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }
    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}
