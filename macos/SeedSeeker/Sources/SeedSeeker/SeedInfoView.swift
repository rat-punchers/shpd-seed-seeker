// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct SeedInfoView: View {
    let seed: String
    let mappings: ScoutItemMappings
    @Environment(\.dismiss) private var dismiss
    @State private var filter = ""
    @State private var category = "All"
    @FocusState private var searching: Bool

    struct Entry: Identifiable {
        let category: String
        let index: Int
        let item: ScoutItemMapping
        var id: String { "\(category)-\(index)" }
    }

    static func entries(_ mappings: ScoutItemMappings, category: String, filter: String) -> [Entry] {
        let query = filter.trimmingCharacters(in: .whitespacesAndNewlines)
        let sections = [("Potions", mappings.potions), ("Scrolls", mappings.scrolls), ("Rings", mappings.rings)]
        return sections.filter { category == "All" || category == $0.0 }.flatMap { kind, entries in
            // Class index selects the glyph, so enumerate before filtering.
            entries.enumerated().compactMap { index, item -> Entry? in
                guard query.isEmpty || item.label.localizedStandardContains(query) else { return nil }
                return Entry(category: kind, index: index, item: item)
            }
        }
    }

    var body: some View {
        let entries = Self.entries(mappings, category: category, filter: filter)
        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Label("Item identities", systemImage: "eye").font(.title3.weight(.semibold))
                    Text(seed).monospacedDigit().foregroundStyle(Color.seedAccent).textSelection(.enabled)
                    Spacer()
                    Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
                }
                HStack(spacing: 10) {
                    Picker("Category", selection: $category) {
                        ForEach(["All", "Potions", "Scrolls", "Rings"], id: \.self) { Text($0) }
                    }.pickerStyle(.segmented).labelsHidden().fixedSize()
                    HStack {
                        Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                        TextField("Name or appearance", text: $filter).textFieldStyle(.plain).focused($searching)
                        if !filter.isEmpty {
                            Button("Clear", systemImage: "xmark.circle.fill") { filter = "" }
                                .labelStyle(.iconOnly).buttonStyle(.borderless)
                        }
                    }.padding(.horizontal, 6).frame(height: 23).insetPanel(radius: 5)
                }
            }
            .padding(12)
            Divider()
            if entries.isEmpty {
                ContentUnavailableView.search(text: filter).frame(maxHeight: .infinity)
            } else {
                List(entries) { entry in
                    row(entry)
                }.listStyle(.plain).id(category + filter)
            }
            Divider()
            HStack {
                Text("\(entries.count) identities").monospacedDigit()
                Spacer()
                Text("Control-click an item to copy its identity.")
            }.font(.callout).foregroundStyle(.secondary).padding(.horizontal, 12).padding(.vertical, 8)
        }
        .frame(width: 524, height: 476).background(Color.inspector).tint(Color.seedAccent)
        .onAppear { searching = true }
    }

    private func row(_ entry: Entry) -> some View {
        let artwork = ItemMappingArtwork.shared
        let size = artwork.slotSize * 2
        let entryArt = artwork.categories[entry.category.lowercased()]
        return HStack(spacing: 10) {
            if let entryArt, let image = GameArtwork.atlas?.mappingSprite(
                entry: entry.item, art: entryArt, classIndex: entry.index, pointSize: size
            ) {
                Image(decorative: image, scale: CGFloat(SpriteAtlas.pixelScale)).resizable().interpolation(.none)
                    .frame(width: 23, height: 23)
            } else {
                Image(systemName: "questionmark").frame(width: 23)
            }
            Text(entry.item.name).fontWeight(.medium)
                .frame(maxWidth: .infinity, alignment: .leading)
            Text(entry.item.appearance).foregroundStyle(.secondary)
                .frame(width: 146, alignment: .leading)
        }
        .padding(.vertical, 2).contentShape(Rectangle())
        .accessibilityElement(children: .ignore).accessibilityLabel(entry.item.label)
        .contextMenu {
            Button("Copy Identity", systemImage: "doc.on.doc") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(entry.item.label, forType: .string)
            }
        }
    }
}
