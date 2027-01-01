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
            .defaultSize(width: 1_320, height: 810)
            .commands {
                CommandGroup(after: .appInfo) {
                    CheckForUpdatesView(updater: updaterController.updater)
                }
            }
        // A single window owns the helper across all open search windows.
        Window("Environments", id: "environments") {
            EnvironmentsView(session: delegate.cluster)
                .frame(minWidth: 400, minHeight: 440)
        }
        .defaultSize(width: 480, height: 640)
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

private struct ChallengesSettingsView: View {
    @AppStorage("challenges") private var challenges = 0

    var body: some View {
        Form {
            Section {
                Text("Searches simulate runs with the selected challenges enabled.")
                    .foregroundStyle(.secondary)
            }
            Section("Challenges") {
                ForEach(Challenge.allCases, id: \.rawValue) { challenge in
                    VStack(alignment: .leading, spacing: 2) {
                        Toggle(challenge.label, isOn: binding(for: challenge))
                        Text(challenge.changesLevelGeneration
                             ? "changes level generation" : "no effect on seed content")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
        }
        .formStyle(.grouped)
        .frame(width: 460, height: 570)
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
