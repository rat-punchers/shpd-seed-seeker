// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Unidentified potions, scrolls (uppercase runes), and rings for a seed.
struct AnalyzeIdentitiesPanel: View {
    let identities: SeedReportDocument.Identities
    let onInspect: (AnalyzeDetailTarget) -> Void

    var body: some View {
        DisclosureGroup {
            VStack(alignment: .leading, spacing: 12) {
                identityRow("Potions", identities.potions, uppercase: false)
                identityRow("Scrolls", identities.scrolls, uppercase: true)
                identityRow("Rings", identities.rings, uppercase: false)
            }
            .padding(.vertical, 8)
        } label: {
            HStack(spacing: 10) {
                AnalyzeDungeonIcon(kind: .catalog, pointSize: 24)
                Text("Identities").font(.headline)
                Spacer()
                HStack(spacing: 0) {
                    ForEach([identities.potions.first, identities.scrolls.first, identities.rings.first]
                        .compactMap { $0 }.enumerated(), id: \.offset) { _, item in
                        ReportSpriteView(spriteIndex: item.spriteIndex, icon: item.icon, pointSize: 24)
                    }
                }
                .accessibilityHidden(true)
            }
            .frame(minHeight: 36)
        }
        .accessibilityHint("Show unidentified potions, scrolls and rings")
        .padding(.horizontal, 14).padding(.vertical, 10)
        .background(AppTheme.surface, in: .rect(cornerRadius: 18))
    }

    private func identityRow(
        _ title: String,
        _ items: [SeedReportDocument.Identity],
        uppercase: Bool
    ) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(items) { item in
                        let appearance = uppercase
                            ? item.appearance.uppercased()
                            : item.appearance.lowercased()
                        Button {
                            onInspect(.identity(item))
                        } label: {
                            VStack(spacing: 3) {
                                ReportSpriteView(spriteIndex: item.spriteIndex, icon: item.icon, pointSize: 26)
                                Text(shortName(item.name))
                                    .font(.caption2.weight(.semibold))
                                    .lineLimit(1)
                                Text(appearance)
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
                        .accessibilityLabel("\(item.name), \(appearance)")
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
