// SPDX-License-Identifier: GPL-3.0-or-later
import AppKit
import ImageIO
import SeedSeekerKit
import SwiftUI

/// The inline map stays attached to its floor; the sheet owns a separate map
/// and navigation state. Only the selected trinket belongs to the shared Scout.
struct LevelMapView: View {
    let world: ScoutWorld
    let depth: Int
    let floors: [Int]
    let challenges: Int
    let active: Bool
    let changingTrinket: Bool
    let onSelectTrinket: (String) -> Void
    @State private var expandedMap: ExpandedMapSelection?

    private struct ExpandedMapSelection: Identifiable {
        let id = UUID()
        let branch: Int
        let secrets: Bool
    }

    var body: some View {
        LevelMapPanel(world: world, depth: depth, challenges: challenges,
                      animated: active && expandedMap == nil, mapHeight: 260, onExpand: { branch, secrets in
                          expandedMap = ExpandedMapSelection(branch: branch, secrets: secrets)
                      })
            .padding(.vertical, 8)
            .sheet(item: $expandedMap) { selection in
                ExpandedLevelMapView(world: world, initialDepth: depth, floors: floors,
                                     initialBranch: selection.branch, initialSecrets: selection.secrets,
                                     challenges: challenges, changingTrinket: changingTrinket,
                                     onSelectTrinket: onSelectTrinket)
            }
    }
}


/// Loading follows the disclosed map's request, independently of visibility.
/// Visibility only pauses animation, so stale scroll geometry cannot strand a
/// newly opened inline map on its loading indicator.
struct LevelMapPanel: View {
    let world: ScoutWorld
    let depth: Int
    let challenges: Int
    let animated: Bool
    var mapHeight: CGFloat?
    var onExpand: ((Int, Bool) -> Void)?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var branchSelection: (profile: LevelMapRequest, branch: Int)?
    @State private var secrets = false
    @State private var bundle: LevelMapBundle?
    @State private var loadedKey: LevelMapRequest?
    @State private var parentKey: LevelMapRequest?
    @State private var parentBranches: [LevelMapDocument.Branch] = []
    @State private var error: String?
    @State private var retry = 0
    @State private var controls = MapControls()

    init(world: ScoutWorld, depth: Int, challenges: Int, animated: Bool,
         mapHeight: CGFloat? = nil, onExpand: ((Int, Bool) -> Void)? = nil,
         initialBranch: Int = 0, initialSecrets: Bool = false) {
        self.world = world; self.depth = depth; self.challenges = challenges
        self.animated = animated; self.mapHeight = mapHeight; self.onExpand = onExpand
        let profile = LevelMapRequest(seed: world.seed, depth: depth, challenges: challenges,
                                      selectedTrinket: world.selectedTrinket)
        _branchSelection = State(initialValue: (profile, initialBranch))
        _secrets = State(initialValue: initialSecrets)
    }

    private var profile: LevelMapRequest {
        LevelMapRequest(seed: world.seed, depth: depth, challenges: challenges,
                        selectedTrinket: world.selectedTrinket)
    }
    private var branch: Int {
        guard let branchSelection, branchSelection.profile.hasSameLocation(as: profile) else { return 0 }
        return branchSelection.branch
    }
    private var request: LevelMapRequest {
        LevelMapRequest(seed: world.seed, depth: depth, branch: branch,
                        challenges: challenges, selectedTrinket: world.selectedTrinket)
    }
    private var map: LevelMapBundle? { loadedKey == request ? bundle : nil }
    private var branches: [LevelMapDocument.Branch] { parentKey?.hasSameLocation(as: profile) == true ? parentBranches : [] }
    private var title: String {
        branch == 0 ? "Floor \(depth) layout" : (map?.document.kind == "imp_vault" ? "Imp Vault" : "Blacksmith Mine")
    }
    private struct LoadKey: Hashable { let request: LevelMapRequest; let retry: Int }

    var body: some View {
        VStack(spacing: 10) {
            toolbar
            stage.frame(height: mapHeight)
                .overlay(alignment: .topTrailing) {
                    if let onExpand {
                        Button { onExpand(branch, secrets) } label: { Label("Expand", systemImage: "arrow.up.left.and.arrow.down.right") }
                            .buttonStyle(.borderedProminent).tint(Color.action)
                            .controlSize(.small).padding(8)
                    }
                }
        }
        .task(id: LoadKey(request: request, retry: retry)) {
            let requested = request, parent = profile
            error = nil
            do {
                // Refresh branch availability with the trinket, while keeping
                // the selected area when it still exists in the new scene.
                if parentKey != parent {
                    let main = try await LevelMapClient.shared.load(parent)
                    guard !Task.isCancelled, requested == request else { return }
                    parentKey = parent; parentBranches = main.document.branches
                    if requested.branch == 0 {
                        bundle = main; loadedKey = requested
                        return
                    }
                    if !parentBranches.contains(where: { $0.branch == requested.branch }) {
                        branchSelection = nil
                        return
                    }
                }
                let next = try await LevelMapClient.shared.load(requested)
                guard !Task.isCancelled, requested == request else { return }
                bundle = next; loadedKey = requested
            } catch {
                guard !Task.isCancelled, requested == request else { return }
                self.error = error.localizedDescription
            }
        }
    }

    private var toolbar: some View {
        HStack {
            if !branches.isEmpty {
                Picker("Level area", selection: Binding(get: { branch }, set: { branchSelection = (profile, $0) })) {
                    Text("Main").tag(0)
                    ForEach(branches) { Text($0.label).tag($0.branch) }
                }.pickerStyle(.segmented).labelsHidden().fixedSize()
            }
            if branches.isEmpty, onExpand == nil {
                Text(Region.at(depth).rawValue).font(.title3.bold())
            }
            Spacer(minLength: 0)
            HStack(spacing: 5) {
                zoomButton("Zoom out", "minus", factor: 1 / 1.5)
                zoomButton("Fit map", "arrow.down.right.and.arrow.up.left", factor: 0)
                zoomButton("Zoom in", "plus", factor: 1.5)
            }.disabled(map == nil)
            Toggle(isOn: $secrets) {
                if let count = map?.document.secretCount, count > 0 {
                    Text("Secrets (\(count))")
                } else { Text("Secrets") }
            }.toggleStyle(.button)
                .disabled(map?.document.secretCount == 0)
                .help(map?.document.secretCount == 0 ? "No secrets on this map" : "Reveal secret rooms, doors and traps")
        }
    }

    private func zoomButton(_ title: String, _ icon: String, factor: CGFloat) -> some View {
        Button(title, systemImage: icon) { controls.zoom(by: factor) }
            .labelStyle(.iconOnly).help(title)
    }

    private var stage: some View {
        ZStack {
            Color(rgb: 0x111221)
            // Keep the AppKit viewport mounted while loading. Replacing it
            // with the spinner would discard zoom and pan on trinket changes.
            TimelineView(.animation(paused: !animated || reduceMotion || map == nil)) { _ in
                NativeLevelMap(bundle: map, request: request, secrets: secrets,
                               time: ProcessInfo.processInfo.systemUptime * 1000, reduceMotion: reduceMotion,
                               label: title, controls: controls)
            }
            if let error {
                VStack(spacing: 10) {
                    Label("Couldn’t load this map", systemImage: "map").font(.headline)
                    Text(error).font(.caption).multilineTextAlignment(.center)
                    Button("Try Again") { retry += 1 }
                }.foregroundStyle(.white).padding(18).background(.white.opacity(0.10), in: RoundedRectangle(cornerRadius: 12))
            } else if map == nil {
                VStack(spacing: 10) {
                    ProgressView().controlSize(.small).colorScheme(.dark)
                    Text("Charting \(branch == 0 ? "floor \(depth)" : "the quest level")…").font(.caption)
                }.foregroundStyle(.white)
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .accessibilityElement(children: .contain).accessibilityLabel(title)
    }
}
