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
            VStack(alignment: .leading, spacing: 15) {
                HStack {
                    Label("Item identities", systemImage: "eye").font(.title2.bold())
                    Text(seed).monospaced().foregroundStyle(Color.iris).textSelection(.enabled)
                    Spacer()
                    Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
                }
                HStack(spacing: 16) {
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
                    }.padding(8).insetPanel(radius: 8)
                }
            }
            .padding(20)
            Divider()
            if entries.isEmpty {
                ContentUnavailableView.search(text: filter).frame(maxHeight: .infinity)
            } else {
                ScrollView {
                    LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 9) {
                        ForEach(entries) { entry in
                            row(entry)
                        }
                    }.padding(18)
                }.id(category + filter)
            }
            Divider()
            HStack {
                Text("\(entries.count) identities").monospacedDigit()
                Spacer()
                Text("Control-click an item to copy its identity.")
            }.font(.callout).foregroundStyle(.secondary).padding(14)
        }
        .frame(width: 636, height: 580).background(Color.inspector).tint(Color.iris)
        .onAppear { searching = true }
    }

    private func row(_ entry: Entry) -> some View {
        let artwork = ItemMappingArtwork.shared
        let size = artwork.slotSize * 3
        let entryArt = artwork.categories[entry.category.lowercased()]
        return HStack(spacing: 10) {
            if let entryArt, let image = GameArtwork.atlas?.mappingSprite(
                entry: entry.item, art: entryArt, classIndex: entry.index, pointSize: size
            ) {
                Image(decorative: image, scale: CGFloat(SpriteAtlas.pixelScale)).resizable().interpolation(.none)
                    .frame(width: 44, height: 44)
            } else {
                Image(systemName: "questionmark").frame(width: 44)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(entry.item.name).font(.headline)
                Text(entry.item.appearance).foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
        }
        .padding(9).insetPanel(radius: 10)
        .accessibilityElement(children: .ignore).accessibilityLabel(entry.item.label)
        .contextMenu {
            Button("Copy Identity", systemImage: "doc.on.doc") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(entry.item.label, forType: .string)
            }
        }
    }
}
