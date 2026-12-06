// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct SeedReportView: View {
    @Bindable var session: AnalyzeSession
    @State private var mapDepth: Int?
    @State private var mapBranch = 0

    var body: some View {
        Group {
            if session.loading && session.report == nil {
                ProgressView("Generating report")
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if let error = session.error, session.report == nil {
                ContentUnavailableView("Could not analyze", systemImage: "exclamationmark.triangle",
                                       description: Text(error))
            } else if let report = session.report {
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        RunHeader(report: report)
                        AnalyzeRunSettings(session: session)
                        if report.hasSection("trinketOffers"), let trinkets = report.trinkets {
                            TrinketBand(trinkets: trinkets, selected: session.trinket) {
                                session.selectTrinket($0)
                            }
                        }
                        if report.hasSection("identities"), let identities = report.identities {
                            IdentitiesPanel(identities: identities)
                        }
                        if report.hasSection("quests"), let quests = report.quests, !quests.isEmpty {
                            QuestCards(quests: quests, report: report)
                        }
                        DescentRail(report: report, onOpenMap: openMap)
                    }
                    .padding(16)
                    .padding(.bottom, 24)
                }
                .overlay {
                    if session.loading {
                        ProgressView().padding(12).background(.ultraThinMaterial, in: Capsule())
                    }
                }
            }
        }
        .fullScreenCover(isPresented: Binding(
            get: { mapDepth != nil },
            set: { if !$0 { mapDepth = nil } }
        )) {
            if let depth = mapDepth, let world = session.mapWorld {
                LevelMapPanel(
                    world: world,
                    depth: depth,
                    challenges: session.challengeMask,
                    animated: true,
                    expanded: true,
                    floors: reportMapFloors,
                    changingTrinket: session.loading,
                    onSelectTrinket: { session.selectTrinket($0) },
                    onClose: { mapDepth = nil },
                    navigate: navigateMap,
                    initialBranch: mapBranch
                )
                .background {
                    VStack(spacing: 0) { AppTheme.background; Color.black }.ignoresSafeArea()
                }
                .tint(AppTheme.accent)
            }
        }
        .onChange(of: session.id) { _, _ in mapDepth = nil }
    }

    private var reportMapFloors: [Int] {
        session.report?.floors.map(\.depth)
            .filter { EngineInfo.shared.levelMapDepths.contains($0) } ?? []
    }

    private func openMap(depth: Int, branch: Int) {
        mapBranch = branch
        mapDepth = depth
    }

    private func navigateMap(_ delta: Int) {
        guard let depth = mapDepth,
              let index = reportMapFloors.firstIndex(of: depth),
              reportMapFloors.indices.contains(index + delta) else { return }
        mapBranch = 0
        mapDepth = reportMapFloors[index + delta]
    }
}

private struct RunHeader: View {
    let report: SeedReportDocument

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(report.seed.code)
                .font(.title2.monospaced().weight(.bold))
                .foregroundStyle(AppTheme.seed)
            if report.seed.daily {
                Text("Daily run").font(.caption).foregroundStyle(.secondary)
            }
            if let query = report.query {
                Text("Matched \(query.matchedRequirements) of \(query.totalRequirements) requirements")
                    .font(.caption)
                    .foregroundStyle(AppTheme.softGreen)
            }
            ForEach(report.notes, id: \.self) { note in
                Text(note).font(.caption2).foregroundStyle(.secondary)
            }
        }
    }
}

struct AnalyzeRunSettings: View {
    @Bindable var session: AnalyzeSession
    private var challenges: [(mask: Int, name: String)] {
        EngineInfo.shared.challengeNames.map { ($0.key, $0.value) }.sorted { $0.mask < $1.mask }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Run settings").font(.headline)
            Toggle("Lore pages journal", isOn: Binding(
                get: { session.lorePages },
                set: { session.setLorePages($0) }
            ))
            .tint(AppTheme.accent)
            FlowChallengePicker(
                challenges: challenges,
                selected: Set(session.challenges),
                onToggle: { name in
                    var next = Set(session.challenges)
                    if next.contains(name) { next.remove(name) } else { next.insert(name) }
                    session.setChallenges(next.sorted())
                }
            )
        }
        .padding(12)
        .background(AppTheme.surface, in: RoundedRectangle(cornerRadius: 12))
        .disabled(session.loading)
    }
}

private struct FlowChallengePicker: View {
    let challenges: [(mask: Int, name: String)]
    let selected: Set<String>
    let onToggle: (String) -> Void

    var body: some View {
        FlexibleChallengeWrap {
            ForEach(challenges, id: \.mask) { entry in
                let on = selected.contains(entry.name)
                Button {
                    onToggle(entry.name)
                } label: {
                    Text(entry.name.replacingOccurrences(of: "_", with: " ").capitalized)
                        .font(.caption2.weight(.semibold))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(Capsule().fill(on ? AppTheme.accent.opacity(0.3) : AppTheme.raised))
                }
                .buttonStyle(.plain)
            }
        }
    }
}

/// Simple wrapping layout for challenge chips without a third-party flow layout.
private struct FlexibleChallengeWrap<Content: View>: View {
    @ViewBuilder var content: Content
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            // Keep chips readable; LazyVGrid wraps automatically.
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 96), spacing: 6)], alignment: .leading, spacing: 6) {
                content
            }
        }
    }
}
