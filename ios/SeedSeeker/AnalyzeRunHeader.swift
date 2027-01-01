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
            .background { KeepPanorama(artwork: "Stargate").opacity(0.32) }
            .background(AppTheme.surface)
            .clipShape(.rect(cornerRadius: 20))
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
            VStack(alignment: .leading, spacing: 2) {
                Text(report.seed.code)
                    .font(.title2.monospaced().weight(.bold))
                    .foregroundStyle(AppTheme.seed)
                    .minimumScaleFactor(0.75)
                    .textSelection(.enabled)
                if report.seed.daily {
                    Text("Daily run")
                        .font(.caption.weight(.medium))
                        .foregroundStyle(.secondary)
                }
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
        let tint: Color = allMatched ? AppTheme.upgrade : AppTheme.accent
        return HStack(spacing: 6) {
            Image(systemName: allMatched ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                .font(.caption)
            Text("Matches \(query.matchedRequirements) of \(query.totalRequirements) query requirement\(query.totalRequirements == 1 ? "" : "s").")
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
                    AnalyzeDungeonIcon(kind: activeCount > 0 ? .challengeOn : .challengeOff, pointSize: 24)
                    Text("Challenges").font(.headline)
                    Spacer()
                    Text(activeCount == 0 ? "None" : "\(activeCount) active")
                        .font(.subheadline).foregroundStyle(Color.white.opacity(0.75))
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
        .padding(.horizontal, 14).padding(.vertical, 10)
        .background(AppTheme.surface, in: RoundedRectangle(cornerRadius: 18))
        .overlay {
            if session.loading && session.report != nil {
                GlassSheen(shape: RoundedRectangle(cornerRadius: 18))
            }
        }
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
                challengeArt(wireName)
                    .frame(width: 28, height: 28)
                VStack(alignment: .leading, spacing: 2) {
                    Text(challenge.label)
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(active ? AppTheme.upgrade : .primary)
                        .lineLimit(1)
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
                    .fill(active ? AppTheme.accent.opacity(0.24) : AppTheme.raised)
            )
            .overlay {
                RoundedRectangle(cornerRadius: 10)
                    .strokeBorder(
                        active ? AppTheme.accent.opacity(0.6) : Color.white.opacity(0.08),
                        lineWidth: 1
                    )
            }
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(active ? [.isSelected] : [])
    }

    @ViewBuilder
    private func challengeArt(_ wireName: String) -> some View {
        switch wireName {
        case "barren_land":
            ReportSpriteView(spriteIndex: 387, icon: nil, pointSize: 24)
        case "into_darkness":
            ReportSpriteView(spriteIndex: 51, icon: nil, pointSize: 24)
        case "forbidden_runes":
            let scroll = report.identities?.scrolls.first { $0.name == "Scroll of upgrade" }
            ReportSpriteView(spriteIndex: scroll?.spriteIndex ?? 304, icon: scroll?.icon, pointSize: 24)
        case "badder_bosses":
            if let dm300 = AnalyzeArt.bossFilms[15] {
                AnalyzeFilmSprite(spec: dm300, scale: 1.0, animated: false)
            }
        default:
            EmptyView()
        }
    }
}
