// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UniformTypeIdentifiers
import UIKit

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
    var searchSection = SearchSettingsView.Page.dungeon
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
}
