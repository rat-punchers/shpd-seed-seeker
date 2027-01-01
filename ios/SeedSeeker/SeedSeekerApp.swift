// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UniformTypeIdentifiers
import UIKit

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
    case settings, searchSettings, about, presets, clipboardImport, environments, transfer
    var id: String { rawValue }
}

struct SeedSeekerRootView: View {
    @Bindable var model: AppModel
    @Environment(\.scenePhase) private var scenePhase
    @AppStorage(AppModel.scoutUsesAnalyzeBetaKey) private var scoutUsesAnalyzeBeta = true
    @State private var transfer: TransferAction?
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
                    iOSCommunityView(cluster: model.cluster, onOpenEnvironments: { model.sheet = .environments })
                        .matchedTransitionSource(id: "environments-community", in: sheetZoom)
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
            // System pickers and share sheets need a free presenter.
            transfer?.perform(model)
            transfer = nil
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
                        iOSEnvironmentsView(session: model.cluster)
                            .navigationTitle("Environments")
                            .navigationBarTitleDisplayMode(.inline)
                            .toolbar {
                                ToolbarItem(placement: .cancellationAction) {
                                    Button("Close") { model.sheet = nil }
                                }
                            }
                    }
                case .presets: PresetsView(query: $model.query, presets: $model.presets)
                case .transfer:
                    TransferView(model: model) { action in
                        transfer = action
                        model.sheet = nil
                    }
                case .clipboardImport:
                    ClipboardImportView { text in
                        transfer = .paste(text)
                        model.sheet = nil
                    }
                }
            }
            .presentationBackground(AppTheme.background)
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
        case .clipboardImport, .transfer: "more-finder"
        case .environments: model.tab == .community ? "environments-community" : (model.cluster.finderTitle == nil ? "more-finder" : "cluster-finder")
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
