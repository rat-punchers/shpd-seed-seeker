// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct SeedReportView: View {
    @Bindable var session: AnalyzeSession
    let onPersist: () -> Void
    @Environment(\.horizontalSizeClass) private var sizeClass
    @State private var activeMap: MapTarget?
    @State private var detailTarget: AnalyzeDetailTarget?
    @State private var distributionQuest: SeedReportDocument.Quest?
    @State private var visibleDepth: Int?

    private struct MapTarget: Hashable {
        let depth: Int
        let branch: Int
        let name: String?
        var dialogTitle: String { name.map { "\($0) · Floor \(depth)" } ?? "Floor \(depth)" }
        var stepperTitle: String { name ?? "Floor \(depth)" }
    }

    var body: some View {
        Group {
            if session.loading && session.report == nil {
                VStack(spacing: 14) {
                    ProgressView("Analyzing \(session.displaySeedCode)…")
                    Button("Cancel analysis", role: .destructive) {
                        session.cancel()
                    }
                    .buttonStyle(.bordered)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if session.cancelled && session.report == nil {
                ContentUnavailableView {
                    Label("Analysis cancelled", systemImage: "xmark.circle")
                } description: {
                    Text("Retry to generate the report for \(session.displaySeedCode).")
                } actions: {
                    Button("Retry") { session.load(onComplete: onPersist) }
                        .buttonStyle(.borderedProminent)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if let error = session.error, session.report == nil {
                ContentUnavailableView {
                    Label("Could not analyze", systemImage: "exclamationmark.triangle")
                } description: {
                    Text(error)
                } actions: {
                    Button("Retry") { session.load(onComplete: onPersist) }
                        .buttonStyle(.borderedProminent)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if let report = session.report {
                reportContent(report)
            }
        }
        .fullScreenCover(isPresented: Binding(
            get: { activeMap != nil },
            set: { if !$0 { activeMap = nil } }
        )) {
            if let target = activeMap, let world = session.mapWorld {
                let targets = reportMapTargets
                let targetIndex = targets.firstIndex(of: target) ?? 0
                LevelMapPanel(
                    world: world,
                    depth: target.depth,
                    challenges: session.challengeMask,
                    lorePages: session.lorePages,
                    animated: true,
                    expanded: true,
                    floors: reportMapFloors,
                    onClose: { activeMap = nil },
                    navigate: navigateMap,
                    initialBranch: target.branch,
                    analyzeMode: true,
                    analyzeTitle: target.dialogTitle,
                    analyzeStepperTitle: target.stepperTitle,
                    canStepPrevious: targetIndex > 0,
                    canStepNext: targetIndex < targets.count - 1
                )
                .id(target)
                .background {
                    VStack(spacing: 0) { AppTheme.background; Color.black }.ignoresSafeArea()
                }
                .tint(AppTheme.accent)
            }
        }
        .sheet(item: $detailTarget) { target in
            AnalyzeDetailSheet(target: target)
        }
        .sheet(item: $distributionQuest) { quest in
            AnalyzeRewardDistributionSheet(quest: quest, ringGems: session.ringGems)
        }
        .onChange(of: session.id) { _, _ in
            activeMap = nil
            detailTarget = nil
            distributionQuest = nil
            visibleDepth = nil
        }
    }

    private func reportContent(_ report: SeedReportDocument) -> some View {
        let hasTiming = report.hasSection("trinketTiming")
        let selectionDepth = hasTiming ? report.trinkets?.timing?.selectionDepth : nil
        let showTopTrinkets = report.hasSection("trinketOffers") && selectionDepth == nil
        let maxColumnWidth: CGFloat? = sizeClass == .regular ? 780 : nil

        return ScrollViewReader { proxy in
            VStack(spacing: 0) {
                AnalyzeDescentRail(
                    report: report,
                    activeDepth: visibleDepth ?? report.floors.first?.depth
                ) { depth in
                    visibleDepth = depth
                    withAnimation(.easeInOut(duration: 0.25)) {
                        proxy.scrollTo("floor-\(depth)", anchor: .top)
                    }
                }
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 14, pinnedViews: [.sectionHeaders]) {
                        AnalyzeRunHeader(
                            session: session,
                            report: report,
                            onPersist: onPersist,
                            onInspect: { detailTarget = $0 }
                        )
                        if showTopTrinkets, let trinkets = report.trinkets {
                            trinketBand(trinkets, hasTiming: hasTiming)
                                .id("trinket-choice")
                        }
                        ForEach(report.floors) { floor in
                            floorSection(
                                floor,
                                report: report,
                                hasTiming: hasTiming,
                                inlineTrinket: selectionDepth == floor.depth,
                                proxy: proxy
                            )
                        }
                        if !report.notes.isEmpty {
                            notesCard(report.notes)
                        }
                    }
                    .frame(maxWidth: maxColumnWidth, alignment: .leading)
                    .padding(16)
                    .padding(.bottom, 24)
                    .frame(maxWidth: .infinity)
                }
            }
        }
    }

    private func floorSection(
        _ floor: SeedReportDocument.Floor,
        report: SeedReportDocument,
        hasTiming: Bool,
        inlineTrinket: Bool,
        proxy: ScrollViewProxy
    ) -> some View {
        let quests = report.hasSection("quests") ? (report.quests ?? []).filter { $0.depth == floor.depth } : []
        let groups = AnalyzeReportHelpers.floorGroups(floor, quests: report.hasSection("quests") ? (report.quests ?? []) : [])
        let matchedBranchIDs = Set(quests.compactMap { AnalyzeReportHelpers.matchingBranch(for: $0, on: floor)?.branch })
        let extraBranches = report.hasSection("branches")
            ? floor.branches.filter { !matchedBranchIDs.contains($0.branch) }
            : []

        return Section {
            VStack(alignment: .leading, spacing: 12) {
                if inlineTrinket, report.hasSection("trinketOffers"), let trinkets = report.trinkets {
                    trinketBand(trinkets, hasTiming: hasTiming)
                        .id("trinket-choice")
                }
                ForEach(quests) { quest in
                    let branch = report.hasSection("branches")
                        ? AnalyzeReportHelpers.matchingBranch(for: quest, on: floor)
                        : nil
                    AnalyzeQuestCard(
                        quest: quest,
                        items: AnalyzeReportHelpers.questItems(for: quest, on: floor),
                        branch: branch,
                        ringGems: session.ringGems,
                        onOpenBranch: { branchID in
                            openMap(depth: floor.depth, branch: branchID, name: branch.map { AnalyzeReportHelpers.branchLabel($0.kind) })
                        },
                        onInspect: { detailTarget = $0 },
                        onShowDistribution: { distributionQuest = quest }
                    )
                }
                AnalyzeFloorItemSections(groups: groups, ringGems: session.ringGems) { item in
                    detailTarget = .item(item, ringGems: session.ringGems)
                }
                ForEach(extraBranches) { branch in
                    Button {
                        openMap(depth: floor.depth, branch: branch.branch, name: AnalyzeReportHelpers.branchLabel(branch.kind))
                    } label: {
                        Label(AnalyzeReportHelpers.branchLabel(branch.kind), systemImage: "arrow.branch")
                            .font(.caption.weight(.semibold))
                    }
                    .buttonStyle(.glass)
                    .controlSize(.small)
                    .tint(AppTheme.teal)
                }
            }
            .padding(.top, 2)
            .padding(.bottom, 8)
            .id("floor-\(floor.depth)")
            .onAppear { visibleDepth = floor.depth }
        } header: {
            AnalyzeFloorBanner(
                floor: floor,
                report: report,
                heldTrinket: heldTrinket(for: floor.depth, report: report),
                onJumpToTrinket: {
                    withAnimation(.easeInOut(duration: 0.25)) {
                        proxy.scrollTo("trinket-choice", anchor: .top)
                    }
                },
                onOpenMap: { openMap(depth: floor.depth, branch: 0, name: nil) }
            )
        }
    }

    private func trinketBand(_ trinkets: SeedReportDocument.Trinkets, hasTiming: Bool) -> some View {
        AnalyzeTrinketBand(
            trinkets: trinkets,
            hasTiming: hasTiming,
            selected: session.trinket,
            disabled: session.loading,
            onSelect: { session.selectTrinket($0, onComplete: onPersist) },
            onInspect: { detailTarget = $0 }
        )
    }

    private func heldTrinket(for depth: Int, report: SeedReportDocument) -> SeedReportDocument.ItemRef? {
        guard report.hasSection("trinketTiming"),
              let trinkets = report.trinkets,
              let timing = trinkets.timing,
              timing.firstEffectiveDepth > 0,
              depth >= timing.firstEffectiveDepth,
              let selected = trinkets.selected,
              selected != "none"
        else { return nil }
        return trinkets.offers.first { $0.id == selected }
    }

    private func notesCard(_ notes: [String]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Notes").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
            ForEach(notes, id: \.self) { note in
                Text("• \(note)").font(.caption2).foregroundStyle(.secondary)
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(AppTheme.surface, in: RoundedRectangle(cornerRadius: 10))
    }

    private var reportMapFloors: [Int] {
        session.report?.floors.map(\.depth)
            .filter { EngineInfo.shared.levelMapDepths.contains($0) } ?? []
    }

    /// Ordered main floors + quest branches so prev/next steps cleanly through mines/vault too.
    private var reportMapTargets: [MapTarget] {
        guard let report = session.report else { return [] }
        var targets: [MapTarget] = []
        for floor in report.floors where EngineInfo.shared.levelMapDepths.contains(floor.depth) {
            targets.append(MapTarget(depth: floor.depth, branch: 0, name: nil))
            if report.hasSection("branches") {
                for branch in floor.branches {
                    targets.append(
                        MapTarget(
                            depth: floor.depth,
                            branch: branch.branch,
                            name: AnalyzeReportHelpers.branchLabel(branch.kind)
                        )
                    )
                }
            }
        }
        return targets
    }

    private func openMap(depth: Int, branch: Int, name: String?) {
        activeMap = MapTarget(depth: depth, branch: branch, name: name)
    }

    private func navigateMap(_ delta: Int) {
        guard let current = activeMap else { return }
        let targets = reportMapTargets
        guard let index = targets.firstIndex(of: current),
              targets.indices.contains(index + delta)
        else { return }
        activeMap = targets[index + delta]
    }
}
