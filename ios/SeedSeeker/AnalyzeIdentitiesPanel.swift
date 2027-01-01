// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct AnalyzeIdentitiesPanel: View {
    let identities: SeedReportDocument.Identities
    let onInspect: (AnalyzeDetailTarget) -> Void
    @State private var filter = ""
    @State private var page = 0
    @Environment(\.dynamicTypeSize) private var type

    private var groups: [[SeedReportDocument.Identity]] {
        [identities.potions, identities.scrolls, identities.rings]
    }

    private var matches: [SeedReportDocument.Identity] {
        let query = filter.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return groups[page] }
        return groups.flatMap { $0 }.filter {
            $0.name.localizedCaseInsensitiveContains(query) || $0.appearance.localizedCaseInsensitiveContains(query)
        }
    }

    var body: some View {
        DisclosureGroup {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Image(systemName: "magnifyingglass").foregroundStyle(.secondary).accessibilityHidden(true)
                    TextField("Name, color, rune or gem", text: $filter)
                        .autocorrectionDisabled().textInputAutocapitalization(.never)
                    if !filter.isEmpty {
                        Button("Clear", systemImage: "xmark.circle.fill") { filter = "" }
                            .labelStyle(.iconOnly).frame(width: 44, height: 44)
                    }
                }
                .padding(.horizontal, 12).frame(minHeight: 46)
                .background(AppTheme.background, in: .rect(cornerRadius: 14))
                if filter.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Picker("Identity type", selection: $page) {
                        Text("Potions").tag(0)
                        Text("Scrolls").tag(1)
                        Text("Rings").tag(2)
                    }.pickerStyle(.segmented)
                } else if matches.isEmpty {
                    Text("No matching identities").font(.subheadline).foregroundStyle(.secondary)
                }
                let cols = type.isAccessibilitySize ? [GridItem(.flexible())] : [GridItem(.adaptive(minimum: 140))]
                LazyVGrid(columns: cols, spacing: 8) {
                    ForEach(matches) { item in identity(item) }
                }
            }.padding(.vertical, 8)
        } label: {
            HStack(spacing: 10) {
                AnalyzeDungeonIcon(kind: .catalog, pointSize: 24)
                Text("Identities").font(.headline)
                Spacer()
                if !type.isAccessibilitySize {
                    HStack(spacing: 0) {
                        ForEach(groups.compactMap(\.first).enumerated(), id: \.offset) { _, item in
                            ReportSpriteView(spriteIndex: item.spriteIndex, icon: item.icon, pointSize: 24)
                        }
                    }.accessibilityHidden(true)
                }
            }.frame(minHeight: 44)
        }
        .accessibilityHint("Search unidentified potions, scrolls and rings")
        .padding(.horizontal, 14).padding(.vertical, 10)
        .background(AppTheme.surface, in: .rect(cornerRadius: 18))
    }

    private func identity(_ item: SeedReportDocument.Identity) -> some View {
        let appearance = item.name.hasPrefix("Scroll of ") ? item.appearance.uppercased() : item.appearance.lowercased()
        return Button { onInspect(.identity(item)) } label: {
            HStack(spacing: 8) {
                ReportSpriteView(spriteIndex: item.spriteIndex, icon: item.icon, pointSize: 30)
                VStack(alignment: .leading, spacing: 3) {
                    Text(appearance).font(.caption.weight(.bold)).foregroundStyle(AppTheme.seed)
                    Text(shortName(item.name)).font(.caption.weight(.medium))
                }.fixedSize(horizontal: false, vertical: true)
            }
            .multilineTextAlignment(.leading).padding(10)
            .frame(maxWidth: .infinity, minHeight: 62, alignment: .leading)
            .background(AppTheme.raised, in: .rect(cornerRadius: 14)).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(item.name), \(appearance)")
    }

    private func shortName(_ name: String) -> String {
        for prefix in ["Scroll of ", "Potion of ", "Ring of "] where name.hasPrefix(prefix) {
            let tail = String(name.dropFirst(prefix.count))
            return tail.prefix(1).uppercased() + tail.dropFirst()
        }
        return name
    }
}
