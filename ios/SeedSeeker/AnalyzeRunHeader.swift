// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Top header of a seed report: seed title, Copy & Share actions, query match
/// summary, run settings (4 level-gen challenges + Lore Pages), and Identities.
struct AnalyzeRunHeader: View {
    @Bindable var session: AnalyzeSession
    let report: SeedReportDocument
    let onPersist: () -> Void
    let onInspect: (AnalyzeDetailTarget) -> Void
    @State private var sharePayload: SharePayload?

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            titleRow
            if let query = report.query {
                queryMatchBadge(query)
            }
            AnalyzeRunSettings(session: session, onPersist: onPersist)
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
                    .textSelection(.enabled)
                if report.seed.daily {
                    Text("Daily run")
                        .font(.caption.weight(.medium))
                        .foregroundStyle(.secondary)
                }
            }
            Spacer(minLength: 4)
            GlassCopyButton(text: report.seed.code, label: "Copy seed", size: 34)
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
        let tint: Color = allMatched ? AppTheme.accent : .orange
        return HStack(spacing: 6) {
            Image(systemName: allMatched ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                .font(.caption)
            Text("Matches \(query.matchedRequirements) of \(query.totalRequirements) query requirement\(query.totalRequirements == 1 ? "" : "s").")
                .font(.caption.weight(.semibold))
        }
        .foregroundStyle(tint)
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .background(Capsule().fill(tint.opacity(0.16)))
    }
}

struct AnalyzeRunSettings: View {
    @Bindable var session: AnalyzeSession
    let onPersist: () -> Void

    /// Only the 4 challenges that affect level generation (`barren_land`,
    /// `into_darkness`, `forbidden_runes`, `badder_bosses`), matching web-v2.
    private var levelGenChallenges: [(challenge: Challenge, wireName: String)] {
        Challenge.allCases
            .filter(\.changesLevelGeneration)
            .compactMap { challenge in
                guard let name = EngineInfo.shared.challengeNames[challenge.rawValue] else { return nil }
                return (challenge, name)
            }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Run settings").font(.headline)
                Spacer()
                if session.loading && session.report != nil {
                    HStack(spacing: 6) {
                        ProgressView().controlSize(.mini)
                        Text("Regenerating floors…")
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                    }
                }
            }
            Toggle("Lore pages journal", isOn: Binding(
                get: { session.lorePages },
                set: { enabled in
                    session.updateRunSettings(challenges: session.challenges, lorePages: enabled, onComplete: onPersist)
                }
            ))
            .font(.subheadline)
            .tint(AppTheme.accent)

            RequirementsFlowLayout(spacing: 8) {
                ForEach(levelGenChallenges, id: \.challenge.rawValue) { entry in
                    let active = session.challenges.contains(entry.wireName)
                    Button {
                        var next = Set(session.challenges)
                        if active { next.remove(entry.wireName) } else { next.insert(entry.wireName) }
                        session.updateRunSettings(
                            challenges: next.sorted(),
                            lorePages: session.lorePages,
                            onComplete: onPersist
                        )
                    } label: {
                        Text(entry.challenge.label)
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(active ? AppTheme.upgrade : Color.primary)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(
                                Capsule().fill(active ? AppTheme.accent.opacity(0.28) : AppTheme.raised)
                            )
                            .overlay {
                                Capsule().strokeBorder(
                                    active ? AppTheme.accent.opacity(0.6) : Color.white.opacity(0.08),
                                    lineWidth: 1
                                )
                            }
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(active ? [.isSelected] : [])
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
        .padding(12)
        .background(AppTheme.surface, in: RoundedRectangle(cornerRadius: 12))
        .overlay {
            if session.loading && session.report != nil {
                GlassSheen(shape: RoundedRectangle(cornerRadius: 12))
            }
        }
        .disabled(session.loading)
    }
}

struct AnalyzeIdentitiesPanel: View {
    let identities: SeedReportDocument.Identities
    let onInspect: (AnalyzeDetailTarget) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Identities").font(.headline)
            identityRow("Potions", identities.potions)
            identityRow("Scrolls", identities.scrolls)
            identityRow("Rings", identities.rings)
        }
        .padding(12)
        .background(AppTheme.surface, in: RoundedRectangle(cornerRadius: 12))
    }

    private func identityRow(_ title: String, _ items: [SeedReportDocument.Identity]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(items) { item in
                        Button {
                            onInspect(.identity(item))
                        } label: {
                            VStack(spacing: 3) {
                                ReportSpriteView(spriteIndex: item.spriteIndex, icon: item.icon, pointSize: 26)
                                Text(shortName(item.name))
                                    .font(.caption2.weight(.semibold))
                                    .lineLimit(1)
                                Text(item.appearance.lowercased())
                                    .font(.caption2)
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                            .frame(width: 72)
                            .padding(.vertical, 6)
                            .background(AppTheme.raised, in: RoundedRectangle(cornerRadius: 8))
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("\(item.name), \(item.appearance)")
                    }
                }
            }
        }
    }

    private func shortName(_ name: String) -> String {
        for prefix in ["Scroll of ", "Potion of ", "Ring of "] where name.hasPrefix(prefix) {
            let tail = String(name.dropFirst(prefix.count))
            return tail.prefix(1).uppercased() + tail.dropFirst()
        }
        return name
    }
}
