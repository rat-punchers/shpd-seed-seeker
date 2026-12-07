// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct SeedReportView: View {
    @Bindable var session: AnalyzeSession
    let onPersist: () -> Void
    var onScrollMetrics: ((_ jump: @escaping (Int) -> Void, _ bannerTops: [Int: CGFloat], _ contentTops: [Int: CGFloat]) -> Void)? = nil
    @Environment(\.horizontalSizeClass) private var sizeClass
    @State private var activeMap: AnalyzeReportHelpers.MapTarget?
    @State private var detailTarget: AnalyzeDetailTarget?
    @State private var distributionQuest: SeedReportDocument.Quest?
    @State private var visibleDepth: Int?
    @State private var bannerTops: [Int: CGFloat] = [:]
    @State private var contentTops: [Int: CGFloat] = [:]
    @State private var jumpTargetDepth: Int?
    @State private var needsSettleCorrection = false
    @State private var scrollAtBottom = false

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
                let reportFloor = session.report?.floors.first { $0.depth == target.depth }
                let feeling = target.branch == 0 && session.report?.hasSection("feelings") == true
                    ? FloorFeeling.fromReport(reportFloor?.feeling)
                    : nil
                let pots = target.branch == 0 ? reportFloor.flatMap { floor in
                    session.report.map { AnalyzeReportHelpers.alchemyPots(for: floor, in: $0) }
                } ?? [] : []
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
                    analyzeFeeling: feeling,
                    analyzeAlchemyPots: pots,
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
            bannerTops = [:]
            jumpTargetDepth = nil
            needsSettleCorrection = false
            scrollAtBottom = false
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
                    activeDepth: visibleDepth
                ) { depth in
                    jumpToFloor(depth, proxy: proxy)
                }
                .onAppear {
                    onScrollMetrics?({ jumpToFloor($0, proxy: proxy) }, bannerTops, contentTops)
                }
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0, pinnedViews: [.sectionHeaders]) {
                        AnalyzeRunHeader(
                            session: session,
                            report: report,
                            onPersist: onPersist,
                            onInspect: { detailTarget = $0 }
                        )
                        .padding(.bottom, 14)
                        if showTopTrinkets, let trinkets = report.trinkets {
                            trinketBand(trinkets, hasTiming: hasTiming)
                                .padding(.bottom, 14)
                                .id("trinket-choice")
                        }
                        ForEach(report.floors) { floor in
                            // Unpinned anchor above the Section so scrollTo lands at the
                            // banner's top instead of tucking floor content under it.
                            Color.clear
                                .frame(height: 1)
                                .id("floor-\(floor.depth)")
                            AnalyzeFloorSection(
                                floor: floor,
                                report: report,
                                ringGems: session.ringGems,
                                heldTrinket: AnalyzeReportHelpers.heldTrinket(for: floor.depth, in: report),
                                onJumpToTrinket: {
                                    jumpToTrinket(selectionDepth: selectionDepth, proxy: proxy)
                                },
                                onOpenMap: openMap,
                                onInspect: { detailTarget = $0 },
                                onShowDistribution: { distributionQuest = $0 },
                                onBannerMinYChange: { minY in
                                    bannerTops[floor.depth] = minY
                                    if jumpTargetDepth == nil {
                                        visibleDepth = AnalyzeReportHelpers.activeFloorDepth(bannerTops: bannerTops)
                                    }
                                    onScrollMetrics?({ jumpToFloor($0, proxy: proxy) }, bannerTops, contentTops)
                                },
                                onContentMinYChange: { minY in
                                    contentTops[floor.depth] = minY
                                    onScrollMetrics?({ jumpToFloor($0, proxy: proxy) }, bannerTops, contentTops)
                                },
                                onBannerDisappear: {
                                    bannerTops.removeValue(forKey: floor.depth)
                                    contentTops.removeValue(forKey: floor.depth)
                                    if jumpTargetDepth == nil {
                                        visibleDepth = AnalyzeReportHelpers.activeFloorDepth(bannerTops: bannerTops)
                                    }
                                }
                            ) {
                                if selectionDepth == floor.depth,
                                   report.hasSection("trinketOffers"),
                                   let trinkets = report.trinkets {
                                    trinketBand(trinkets, hasTiming: hasTiming)
                                        .id("trinket-choice")
                                }
                            }
                        }
                        if !report.notes.isEmpty {
                            notesCard(report.notes)
                                .padding(.top, 6)
                        }
                    }
                    .frame(maxWidth: maxColumnWidth, alignment: .leading)
                    .padding(.horizontal, 16)
                    .padding(.top, 16)
                    .padding(.bottom, 24)
                    .frame(maxWidth: .infinity)
                }
                .onScrollGeometryChange(for: Bool.self) { geometry in
                    let maxOffset = max(
                        0,
                        geometry.contentSize.height + geometry.contentInsets.bottom
                            - geometry.containerSize.height
                    )
                    let currentOffset = geometry.contentOffset.y + geometry.contentInsets.top
                    return maxOffset > 0 && currentOffset >= maxOffset - 2
                } action: { _, atBottom in
                    scrollAtBottom = atBottom
                }
                .onScrollPhaseChange { oldPhase, newPhase in
                    if newPhase == .interacting {
                        jumpTargetDepth = nil
                        needsSettleCorrection = false
                        visibleDepth = AnalyzeReportHelpers.activeFloorDepth(bannerTops: bannerTops)
                    } else if oldPhase != .idle, newPhase == .idle,
                              needsSettleCorrection, let target = jumpTargetDepth {
                        needsSettleCorrection = false
                        if !scrollAtBottom, let top = bannerTops[target], abs(top) > 6 {
                            proxy.scrollTo("floor-\(target)", anchor: .top)
                        } else if !scrollAtBottom, bannerTops[target] == nil {
                            proxy.scrollTo("floor-\(target)", anchor: .top)
                        }
                    }
                }
            }
        }
    }

    private func jumpToFloor(_ depth: Int, proxy: ScrollViewProxy) {
        jumpTargetDepth = depth
        visibleDepth = depth
        needsSettleCorrection = true
        withAnimation(.easeInOut(duration: 0.25)) {
            proxy.scrollTo("floor-\(depth)", anchor: .top)
        }
    }

    private func jumpToTrinket(selectionDepth: Int?, proxy: ScrollViewProxy) {
        if let selectionDepth {
            jumpToFloor(selectionDepth, proxy: proxy)
        } else {
            jumpTargetDepth = nil
            needsSettleCorrection = false
            withAnimation(.easeInOut(duration: 0.25)) {
                proxy.scrollTo("trinket-choice", anchor: .top)
            }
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

    private var reportMapTargets: [AnalyzeReportHelpers.MapTarget] {
        guard let report = session.report else { return [] }
        return AnalyzeReportHelpers.mapTargets(in: report, mapDepths: Set(EngineInfo.shared.levelMapDepths))
    }

    private func openMap(depth: Int, branch: Int, name: String?) {
        activeMap = AnalyzeReportHelpers.MapTarget(depth: depth, branch: branch, name: name)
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
