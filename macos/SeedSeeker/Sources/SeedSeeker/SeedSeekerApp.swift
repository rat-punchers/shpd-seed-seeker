import AppKit
import Combine
import SeedSeekerKit
import Sparkle
import SwiftUI

@main
struct SeedSeekerApp: App {
    @NSApplicationDelegateAdaptor(ClusterAppDelegate.self) private var delegate

    init() {
        // AppKit uses milliseconds here. Halve its 1.5-second hover delay
        // for both SwiftUI help tags and the map's NSView tooltip.
        UserDefaults.standard.register(defaults: ["NSInitialToolTipDelay": 750])
        // Applies the saved GPU setting before any search exists. Nothing
        // touches the GPU until the first one starts.
        GpuController.shared.configure()
    }

    // Updates are handled by Sparkle: it schedules background checks (asking
    // the user for permission first) and drives the whole download/install
    // flow. Dev runs via `swift run` execute outside a bundle and see no
    // Info.plist, hence no feed — the updater then stays stopped and the
    // menu item below stays disabled.
    private let updaterController = SPUStandardUpdaterController(
        startingUpdater: Bundle.main.object(forInfoDictionaryKey: "SUFeedURL") != nil,
        updaterDelegate: nil, userDriverDelegate: nil)

    var body: some Scene {
        WindowGroup("Seed Seeker") { ContentView(cluster: delegate.cluster) }
            .defaultSize(width: ContentView.initialSize.width, height: ContentView.initialSize.height)
            .commands {
                WorkspaceCommands()
                CommandGroup(after: .appInfo) {
                    CheckForUpdatesView(updater: updaterController.updater)
                }
            }
        // A single window owns the helper across all open search windows.
        Window("Environments", id: "environments") {
            EnvironmentsView(session: delegate.cluster)
        }
        .defaultSize(width: EnvironmentsView.initialSize.width, height: EnvironmentsView.initialSize.height)
        .windowResizability(.contentMinSize)
        Settings { ChallengesSettingsView() }
    }
}

/// The "Check for Updates…" menu item, enabled whenever Sparkle can check
/// (updater started and no check already in flight).
private struct CheckForUpdatesView: View {
    @ObservedObject private var model: CheckForUpdatesViewModel
    private let updater: SPUUpdater

    init(updater: SPUUpdater) {
        self.updater = updater
        model = CheckForUpdatesViewModel(updater: updater)
    }

    var body: some View {
        Button("Check for Updates…") { updater.checkForUpdates() }
            .disabled(!model.canCheckForUpdates)
    }
}

@MainActor
private final class CheckForUpdatesViewModel: ObservableObject {
    @Published var canCheckForUpdates = false

    init(updater: SPUUpdater) {
        updater.publisher(for: \.canCheckForUpdates).assign(to: &$canCheckForUpdates)
    }
}

struct ChallengesSettingsView: View {
    @AppStorage("challenges") private var challenges = 0

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Label("Challenges", systemImage: "flag.fill").font(.title3.weight(.semibold))
                CountBadge(challenges.nonzeroBitCount).accessibilityLabel("\(challenges.nonzeroBitCount) active challenges")
                Spacer()
                Button("Reset") { challenges = 0 }.disabled(challenges == 0)
            }
            Text("Applies to searches in all windows.")
                .foregroundStyle(.secondary)
            group("Changes level generation", changes: true)
            group("No effect on seed content", changes: false)
        }
        .padding(16).frame(width: 400).background(Color.inspector).tint(Color.seedAccent)
    }

    private func group(_ title: String, changes: Bool) -> some View {
        let rows = Challenge.allCases.filter { $0.changesLevelGeneration == changes }
        return VStack(alignment: .leading, spacing: 8) {
            Text(title).font(.headline)
            VStack(spacing: 0) {
                ForEach(rows, id: \.rawValue) { challenge in
                    if challenge != rows.first { Divider() }
                    Toggle(isOn: binding(for: challenge)) {
                        HStack(spacing: 10) {
                            Image(systemName: symbol(challenge)).foregroundStyle(Color.seedAccent).frame(width: 21)
                            Text(challenge.label)
                            Spacer()
                        }
                    }.toggleStyle(.switch).controlSize(.small).frame(height: 30)
                }
            }
        }
    }

    private func symbol(_ challenge: Challenge) -> String {
        switch challenge {
        case .noFood: "fork.knife"
        case .noArmor: "shield.slash"
        case .noHealing: "cross.vial"
        case .noHerbalism: "leaf"
        case .swarmIntelligence: "ant"
        case .darkness: "moon.stars"
        case .noScrolls: "scroll"
        case .championEnemies: "bolt.shield"
        case .strongerBosses: "crown"
        }
    }

    private func binding(for challenge: Challenge) -> Binding<Bool> {
        Binding {
            challenges & challenge.rawValue != 0
        } set: { enabled in
            if enabled { challenges |= challenge.rawValue }
            else { challenges &= ~challenge.rawValue }
        }
    }
}
