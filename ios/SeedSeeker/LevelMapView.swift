// SPDX-License-Identifier: GPL-3.0-or-later
import ImageIO
import Observation
import SeedSeekerKit
import SwiftUI
import UIKit

/// Each disclosed floor retains its own map. The expanded map has independent
/// floor, branch, secret and viewport state, while trinkets belong to the Scout.
struct LevelMapView: View {
    let world: ScoutWorld
    let depth: Int
    let floors: [Int]
    let challenges: Int
    var active = true
    let changingTrinket: Bool
    let onSelectTrinket: (String) -> Void
    @State private var expandedMap: ExpandedMapSelection?
    @Namespace private var mapZoom

    var body: some View {
        LevelMapPanel(world: world, depth: depth, challenges: challenges,
                      animated: active && expandedMap == nil, mapHeight: 280,
                      onExpand: { branch, secrets in
                          expandedMap = ExpandedMapSelection(world: world, floors: floors,
                                                             changingTrinket: changingTrinket,
                                                             branch: branch, secrets: secrets)
                      })
        // The inline map grows into the full-screen map and shrinks back.
        .matchedTransitionSource(id: "map", in: mapZoom)
        .fullScreenCover(item: $expandedMap) { selection in
            ExpandedLevelMapView(selection: selection, initialDepth: depth,
                                 challenges: challenges,
                                 onSelectTrinket: onSelectTrinket)
                .navigationTransition(.zoom(sourceID: "map", in: mapZoom))
        }
        .onChange(of: world.selectedTrinket) { _, _ in expandedMap?.world = world }
        .onChange(of: changingTrinket) { _, changing in
            expandedMap?.world = world
            expandedMap?.changingTrinket = changing
        }
        .onChange(of: floors) { _, floors in expandedMap?.floors = floors }
        .onChange(of: world.seed) { _, _ in expandedMap = nil }
        .onChange(of: challenges) { _, _ in expandedMap = nil }
    }
}

/// Presentation identity stays stable while the shared Scout produces another
/// trinket preview. The presented view observes this reference directly rather
/// than retaining the world value captured when the cover first opened.
@MainActor @Observable private final class ExpandedMapSelection: Identifiable {
    let id = UUID()
    var world: ScoutWorld
    var floors: [Int]
    var changingTrinket: Bool
    let branch: Int
    let secrets: Bool

    init(world: ScoutWorld, floors: [Int], changingTrinket: Bool, branch: Int, secrets: Bool) {
        self.world = world
        self.floors = floors
        self.changingTrinket = changingTrinket
        self.branch = branch
        self.secrets = secrets
    }
}

private struct ExpandedLevelMapView: View {
    let selection: ExpandedMapSelection
    let initialDepth: Int
    let challenges: Int
    let onSelectTrinket: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var selectedDepth: Int?

    private var depth: Int { selectedDepth ?? initialDepth }

    var body: some View {
        LevelMapPanel(world: selection.world, depth: depth, challenges: challenges,
                      animated: true, expanded: true, floors: selection.floors,
                      changingTrinket: selection.changingTrinket, onSelectTrinket: onSelectTrinket,
                      onClose: { dismiss() }, navigate: navigate,
                      initialBranch: selection.branch, initialSecrets: selection.secrets)
            // Only the unsafe edges show through: the status bar keeps the
            // header's colour and the home indicator sits on the dungeon's black.
            .background {
                VStack(spacing: 0) { AppTheme.background; Color.black }.ignoresSafeArea()
            }
            // A full-screen cover starts a new presentation, outside the app's tint.
            .tint(AppTheme.accent)
    }

    private func navigate(_ delta: Int) {
        guard let index = selection.floors.firstIndex(of: depth),
              selection.floors.indices.contains(index + delta) else { return }
        selectedDepth = selection.floors[index + delta]
    }
}
