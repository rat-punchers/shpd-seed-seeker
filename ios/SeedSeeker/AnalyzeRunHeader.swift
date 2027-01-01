// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Top header of a seed report: seed title, Copy & Share actions, query match
/// summary, run settings (the 4 level-gen challenges), and Identities.
struct AnalyzeRunHeader: View {
    @Bindable var session: AnalyzeSession
    let report: SeedReportDocument
    let onPersist: () -> Void
    let onInspect: (AnalyzeDetailTarget) -> Void
    let onJump: (Int) -> Void
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var sharePayload: SharePayload?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            VStack(alignment: .leading, spacing: 8) {
                titleRow
                if let query = report.query {
                    queryMatchBadge(query)
                    matchedItems
                }
            }
            .padding(14)
            .background(AppTheme.surface)
            .clipShape(.rect(cornerRadius: 14))
            AnalyzeRunSettings(session: session, report: report, onPersist: onPersist)
            if report.hasSection("identities"), let identities = report.identities {
                AnalyzeIdentitiesPanel(identities: identities, onInspect: onInspect)
            }
        }
        .sheet(item: $sharePayload) { payload in
            ShareSheet(items: [payload.text])
        }
    }

    private var titleRow: some View {
        HStack(alignment: .center, spacing: 10) {
            let total = report.floors.reduce(0) { $0 + $1.items.count }
            VStack(alignment: .leading, spacing: 2) {
                Text(session.isResultsTab ? report.seed.code : (report.seed.daily ? "Daily run" : "Dungeon"))
                    .font(.headline).accessibilityAddTraits(.isHeader)
                Text("\(total) items · \(report.floors.count) floors")
                    .font(.subheadline.monospacedDigit()).foregroundStyle(.secondary)
            }
            Spacer(minLength: 4)
            GlassCopyButton(text: report.seed.code, label: "Copy seed", size: 44)
            if let url = session.seedLink.webURL {
                Button {
                    sharePayload = SharePayload(text: url.absoluteString)
                } label: {
                    Image(systemName: "square.and.arrow.up")
                        .font(.subheadline.weight(.semibold))
                        .frame(width: 34, height: 34)
                }
                .buttonStyle(.glass)
                .buttonBorderShape(.circle)
                .disabled(session.loading)
                .accessibilityLabel("Share seed link")
            }
        }
    }

    private func queryMatchBadge(_ query: SeedReportDocument.QueryMatch) -> some View {
        let allMatched = query.matchedRequirements == query.totalRequirements
        let tint: Color = allMatched ? AppTheme.accent : .secondary
        return HStack(spacing: 6) {
            Image(systemName: allMatched ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                .font(.caption)
            Text("\(query.matchedRequirements) of \(query.totalRequirements) matched")
                .font(.caption.weight(.semibold))
        }
        .foregroundStyle(tint)
    }

    @ViewBuilder private var matchedItems: some View {
        let matches = report.floors.flatMap { $0.items.filter(\.matched) }
        if !matches.isEmpty {
            let minimum: CGFloat = typeSize.isAccessibilitySize ? 300 : 146
            LazyVGrid(columns: [GridItem(.adaptive(minimum: minimum), spacing: 8)], spacing: 8) {
                ForEach(matches.enumerated(), id: \.offset) { _, item in
                    Button {
                        onJump(item.depth)
                    } label: {
                        HStack(spacing: 8) {
                            AnalyzeItemSpriteView(item: item, ringGems: session.ringGems, pointSize: 28)
                            VStack(alignment: .leading, spacing: 3) {
                                Text(item.name)
                                    .font(.caption.weight(.semibold))
                                    .multilineTextAlignment(.leading)
                                    .fixedSize(horizontal: false, vertical: true)
                                HStack(spacing: 4) {
                                    Text("Floor \(item.depth)")
                                    Image(systemName: "arrow.down")
                                }
                                .font(.caption.weight(.medium)).foregroundStyle(AppTheme.accent)
                            }
                        }
                        .padding(.horizontal, 8).padding(.vertical, 7)
                        .frame(maxWidth: .infinity, minHeight: 60, alignment: .leading)
                        .background(AppTheme.raised, in: .rect(cornerRadius: 14))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("\(item.name), floor \(item.depth)")
                    .accessibilityHint("Jump to floor \(item.depth)")
                }
            }
        }
    }
}

struct AnalyzeRunSettings: View {
    @Bindable var session: AnalyzeSession
    let report: SeedReportDocument
    let onPersist: () -> Void

    private static let challengeEffects: [String: String] = [
        "barren_land": "Removes generated plants.",
        "into_darkness": "Adds torches to regular floors.",
        "forbidden_runes": "Halves the number of Scrolls of Upgrade that spawn.",
        "badder_bosses": "Adds more exposed wires on floor 15.",
    ]

    /// Only the 4 challenges that affect level generation, matching the web app.
    private var levelGenChallenges: [(challenge: Challenge, wireName: String)] {
        Challenge.allCases
            .filter(\.changesLevelGeneration)
            .compactMap { challenge in
                guard let name = EngineInfo.shared.challengeNames[challenge.rawValue] else { return nil }
                return (challenge, name)
            }
    }

    private var activeCount: Int {
        levelGenChallenges.count { session.challenges.contains($0.wireName) }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            DisclosureGroup {
                challengesSection
            } label: {
                HStack(spacing: 10) {
                    Text("Challenges").font(.headline)
                    Spacer()
                    Text(activeCount == 0 ? "None" : "\(activeCount) active")
                        .font(.subheadline).foregroundStyle(Color.secondary)
                }
                .frame(minHeight: 36)
            }
            if session.loading && session.report != nil {
                HStack(spacing: 6) {
                    ProgressView().controlSize(.mini)
                    Text("Regenerating floors…")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            if let regenError = session.regenError {
                Label(regenError, systemImage: "exclamationmark.triangle.fill")
                    .font(.caption)
                    .foregroundStyle(AppTheme.curse)
                    .padding(8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(AppTheme.curse.opacity(0.14), in: RoundedRectangle(cornerRadius: 8))
            }
        }
        .padding(.horizontal, 14).padding(.vertical, 6)
        .background(AppTheme.surface, in: RoundedRectangle(cornerRadius: 14))
        .disabled(session.loading)
    }

    private var challengesSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Only challenges that affect floor generation are shown.")
                .font(.caption)
                .foregroundStyle(.secondary)
            LazyVGrid(
                columns: [GridItem(.adaptive(minimum: 150), spacing: 8)],
                alignment: .leading,
                spacing: 8
            ) {
                ForEach(levelGenChallenges, id: \.challenge.rawValue) { entry in
                    challengeButton(entry.challenge, wireName: entry.wireName)
                }
            }
        }
    }

    private func challengeButton(_ challenge: Challenge, wireName: String) -> some View {
        let active = session.challenges.contains(wireName)
        return Button {
            var next = Set(session.challenges)
            if active { next.remove(wireName) } else { next.insert(wireName) }
            session.updateRunSettings(
                challenges: next.sorted(),
                lorePages: session.lorePages,
                onComplete: onPersist
            )
        } label: {
            HStack(alignment: .center, spacing: 10) {
                Image(systemName: active ? "checkmark.circle.fill" : "circle")
                    .foregroundStyle(active ? AppTheme.accent : .secondary)
                VStack(alignment: .leading, spacing: 2) {
                    Text(challenge.label)
                        .font(.subheadline.weight(.medium))
                        .foregroundStyle(active ? AppTheme.accent : .primary)
                        .fixedSize(horizontal: false, vertical: true)
                    if let effect = Self.challengeEffects[wireName] {
                        Text(effect)
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                            .lineLimit(2)
                            .multilineTextAlignment(.leading)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity, minHeight: 54, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: 10)
                    .fill(active ? AppTheme.accent.opacity(0.14) : AppTheme.raised)
            )
            .overlay {
                RoundedRectangle(cornerRadius: 10)
                    .strokeBorder(
                        active ? AppTheme.accent.opacity(0.6) : AppTheme.separator,
                        lineWidth: 1
                    )
            }
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(active ? [.isSelected] : [])
    }
}
