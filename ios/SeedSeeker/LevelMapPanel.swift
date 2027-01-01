// SPDX-License-Identifier: GPL-3.0-or-later
import ImageIO
import Observation
import SeedSeekerKit
import SwiftUI
import UIKit

/// Load identity includes the trinket; location identity does not. Changing a
/// trinket refreshes branch availability and scenery without losing zoom/pan.
struct LevelMapPanel: View {
    let world: ScoutWorld
    let depth: Int
    let challenges: Int
    let lorePages: Bool
    let animated: Bool
    var mapHeight: CGFloat?
    var onExpand: ((Int, Bool) -> Void)?
    var expanded: Bool
    var floors: [Int]
    var changingTrinket: Bool
    var onSelectTrinket: (String) -> Void
    var onClose: () -> Void
    var navigate: (Int) -> Void
    var analyzeMode: Bool
    var analyzeTitle: String?
    var analyzeStepperTitle: String?
    var analyzeFeeling: FloorFeeling?
    var analyzeAlchemyPots: [SeedReportDocument.Appearance]
    var canStepPrevious: Bool?
    var canStepNext: Bool?
    var mapTargets: [AnalyzeReportHelpers.MapTarget] = []
    @State var resetID = 0
    @Environment(\.accessibilityReduceMotion) var reduceMotion
    @Environment(\.scenePhase) var scenePhase
    @State var branchSelection: (profile: LevelMapRequest, branch: Int)?
    @State var secrets: Bool
    @State var bundle: LevelMapBundle?
    @State var loadedKey: LevelMapRequest?
    @State var parentKey: LevelMapRequest?
    @State var parentBranches: [LevelMapDocument.Branch] = []
    @State var error: String?
    @State var retry = 0
    @State var toolbarWidth: CGFloat = 0
    @Namespace var branchLens

    init(world: ScoutWorld, depth: Int, challenges: Int, lorePages: Bool = false, animated: Bool,
         mapHeight: CGFloat? = nil, onExpand: ((Int, Bool) -> Void)? = nil,
         expanded: Bool = false, floors: [Int] = [], changingTrinket: Bool = false,
         onSelectTrinket: @escaping (String) -> Void = { _ in },
         onClose: @escaping () -> Void = {}, navigate: @escaping (Int) -> Void = { _ in },
         initialBranch: Int = 0, initialSecrets: Bool = false,
         analyzeMode: Bool = false, analyzeTitle: String? = nil,
         analyzeStepperTitle: String? = nil, analyzeFeeling: FloorFeeling? = nil,
         analyzeAlchemyPots: [SeedReportDocument.Appearance] = [],
         canStepPrevious: Bool? = nil, canStepNext: Bool? = nil,
         mapTargets: [AnalyzeReportHelpers.MapTarget] = []) {
        self.world = world
        self.depth = depth
        self.challenges = challenges
        self.lorePages = lorePages
        self.animated = animated
        self.mapHeight = mapHeight
        self.onExpand = onExpand
        self.expanded = expanded
        self.floors = floors
        self.changingTrinket = changingTrinket
        self.onSelectTrinket = onSelectTrinket
        self.onClose = onClose
        self.navigate = navigate
        self.analyzeMode = analyzeMode
        self.analyzeTitle = analyzeTitle
        self.analyzeStepperTitle = analyzeStepperTitle
        self.analyzeFeeling = analyzeFeeling
        self.analyzeAlchemyPots = analyzeAlchemyPots
        self.canStepPrevious = canStepPrevious
        self.canStepNext = canStepNext
        self.mapTargets = mapTargets
        let profile = LevelMapRequest(seed: world.seed, depth: depth, challenges: challenges,
                                      lorePages: lorePages, selectedTrinket: world.selectedTrinket)
        _branchSelection = State(initialValue: (profile, initialBranch))
        _secrets = State(initialValue: initialSecrets)
    }

    var profile: LevelMapRequest {
        LevelMapRequest(seed: world.seed, depth: depth, challenges: challenges,
                        lorePages: lorePages, selectedTrinket: world.selectedTrinket)
    }
    var location: LevelMapRequest {
        LevelMapRequest(seed: world.seed, depth: depth, challenges: challenges,
                        lorePages: lorePages, selectedTrinket: nil)
    }
    var branch: Int {
        guard let branchSelection, branchSelection.profile.hasSameLocation(as: profile) else { return 0 }
        return branchSelection.branch
    }
    var request: LevelMapRequest {
        LevelMapRequest(seed: world.seed, depth: depth, branch: branch,
                        challenges: challenges, lorePages: lorePages,
                        selectedTrinket: world.selectedTrinket)
    }
    var map: LevelMapBundle? { loadedKey == request ? bundle : nil }
    var branches: [LevelMapDocument.Branch] {
        parentKey?.hasSameLocation(as: profile) == true ? parentBranches : []
    }
    var title: String {
        branch == 0 ? "Floor \(depth) layout" : (map?.document.kind == "imp_vault" ? "Imp Vault" : "Blacksmith Mine")
    }
    var floorIndex: Int { floors.firstIndex(of: depth) ?? 0 }
    struct LoadKey: Hashable { let request: LevelMapRequest; let retry: Int }

    var body: some View {
        VStack(spacing: 0) {
            if expanded && analyzeMode {
                analyzeHeader
            } else if expanded {
                ScoutFloorHeading(depth: depth, world: world, onCloseMap: onClose)
                    .padding(.horizontal, 16).padding(.vertical, 4)
                HStack(spacing: 12) {
                    trinketShortcuts
                    if branches.isEmpty {
                        Spacer(minLength: 0)
                        secretToggle
                    }
                }
                .padding(.horizontal, 16).padding(.vertical, 6)
                .zIndex(1)
                if !branches.isEmpty { toolbar.zIndex(1) }
            } else {
                toolbar.zIndex(1)
            }
            // Controls draw above the map so pressed glass can stretch over it.
            stage
                .frame(height: mapHeight)
                .frame(maxHeight: expanded ? .infinity : nil)
        }
        .background(expanded ? AppTheme.background : AppTheme.surface)
        .clipShape(RoundedRectangle(cornerRadius: expanded ? 0 : 20))
        .onChange(of: location) { _, _ in if !analyzeMode { branchSelection = nil } }
        .task(id: LoadKey(request: request, retry: retry)) {
            let requested = request, parent = profile
            error = nil
            do {
                if !analyzeMode && parentKey != parent {
                    let main = try await LevelMapClient.shared.load(parent)
                    guard !Task.isCancelled, requested == request else { return }
                    parentKey = parent
                    parentBranches = main.document.branches
                    if requested.branch == 0 {
                        bundle = main
                        loadedKey = requested
                        return
                    }
                    if !parentBranches.contains(where: { $0.branch == requested.branch }) {
                        branchSelection = nil
                        return
                    }
                }
                let next = try await LevelMapClient.shared.load(requested)
                guard !Task.isCancelled, requested == request else { return }
                bundle = next
                loadedKey = requested
            } catch {
                guard !Task.isCancelled, requested == request else { return }
                self.error = error.localizedDescription
            }
        }
    }
}
