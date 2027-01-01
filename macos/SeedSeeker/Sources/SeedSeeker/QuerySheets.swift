// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct QuerySummary: View {
    let query: SavedQuery

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                ForEach(Array(query.requirements.prefix(7).enumerated()), id: \.offset) { _, row in
                    if let item = row.item {
                        ItemSpriteView(item: item, pointSize: 27, label: item.name).help(item.name)
                    } else {
                        WildcardSpriteView(kind: row.kind, pointSize: 27)
                    }
                }
                if query.requirements.count > 7 { Text("+\(query.requirements.count - 7)") }
                if query.boardResin != nil { ItemSpriteView(item: arcaneResinItem, pointSize: 27) }
                Spacer()
                Label("Floor \(query.maximumDepth)", systemImage: "square.stack.3d.down.right")
                    .foregroundStyle(Color.iris)
            }
            Divider()
            HStack {
                Text("\(query.slotCount) \(query.slotCount == 1 ? "requirement" : "requirements")")
                Spacer()
                Text("\(query.challenges.nonzeroBitCount) challenges")
                Spacer()
                Text(query.autoApplyTrinket ? "AutoTrinket on" : "AutoTrinket off")
            }.font(.callout).foregroundStyle(.secondary)
        }
        .padding(14).insetPanel()
    }
}

struct SavePresetSheet: View {
    let query: SavedQuery
    let presets: [QueryPreset]
    let save: (String) -> Void
    @State private var name = ""
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focused: Bool
    private var cleanName: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var existing: Bool {
        presets.contains { $0.name.localizedCaseInsensitiveCompare(cleanName) == .orderedSame }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Label("Save preset", systemImage: "bookmark.fill").font(.title2.bold())
            QuerySummary(query: query)
            TextField("Preset name", text: $name).textFieldStyle(.roundedBorder).controlSize(.large).focused($focused)
            if existing {
                Label("Saving will replace your existing preset with this name.", systemImage: "exclamationmark.triangle")
                    .foregroundStyle(Color.shatteredYellow)
            } else {
                Text("Find this search under Saved in the preset library.").foregroundStyle(.secondary)
            }
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button(existing ? "Replace Preset" : "Save Preset") {
                    save(cleanName)
                    dismiss()
                }.keyboardShortcut(.defaultAction).disabled(cleanName.isEmpty)
            }
        }
        .padding(22).frame(width: 456).background(Color.inspector).tint(Color.iris)
        .onAppear { focused = true }
    }
}

struct ShareQuerySheet: View {
    let query: SavedQuery
    let resultsQuery: SavedQuery?
    let count: Int
    @Environment(\.dismiss) private var dismiss
    @State private var format: CopiedQuery = .link
    @State private var copied = false
    @State private var failed = false

    private var payload: String? {
        switch format {
        case .link: try? DeepLink.encodeLink(for: query)
        case .search: try? ResultsExport.queryDocument(for: query)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Label("Share search", systemImage: "square.and.arrow.up").font(.title2.bold())
                Spacer()
                Picker("Format", selection: $format) {
                    Text("Link").tag(CopiedQuery.link)
                    Text("JSON").tag(CopiedQuery.search)
                }.pickerStyle(.segmented).labelsHidden().fixedSize()
            }
            QuerySummary(query: query)
            if let payload {
                ScrollView {
                    Text(verbatim: payload).font(.callout.monospaced())
                        .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
                        .padding(12)
                }
                .frame(height: format == .link ? 92 : 218).insetPanel()
                if failed { Text("Can’t copy right now. Select the text above and try again.").foregroundStyle(Color.shatteredYellow) }
                Text("Shares the search settings. Use Export to include results and the search that produced them.")
                    .fixedSize(horizontal: false, vertical: true).foregroundStyle(.secondary)
                if count > 0, let resultsQuery, resultsQuery != query {
                    Label("Your \(count) results came from a different search.", systemImage: "info.circle")
                        .foregroundStyle(Color.shatteredYellow)
                }
                HStack {
                    if format == .link, let url = URL(string: payload) {
                        ShareLink(item: url) { Label("Share…", systemImage: "square.and.arrow.up") }
                    }
                    Spacer()
                    Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
                    Button(copied ? "Copied" : format == .link ? "Copy Link" : "Copy JSON",
                           systemImage: copied ? "checkmark" : "doc.on.doc") {
                        NSPasteboard.general.clearContents()
                        copied = NSPasteboard.general.setString(payload, forType: .string)
                        failed = !copied
                    }.keyboardShortcut(.defaultAction)
                }
            } else {
                Text(query.board.problems.first?.message ?? "Add a valid requirement to share this search.")
                    .foregroundStyle(Color.shatteredYellow)
                Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
            }
        }
        .padding(22).frame(width: 490).background(Color.inspector).tint(Color.iris)
        .onChange(of: format) { copied = false; failed = false }
        .task(id: copied) {
            guard copied else { return }
            do { try await Task.sleep(for: .seconds(2)) } catch { return }
            copied = false
        }
    }
}

struct BlanketHelp: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label("Blanket requirements", systemImage: "square.stack.3d.up").font(.title3.bold())
            Text("Each blanket checks one item already fulfilling a requirement or contributing Arcane Resin. All its filters must match that same item.")
            VStack(alignment: .leading, spacing: 9) {
                HStack {
                    ForEach(["wand_lightning", "wand_disintegration", "wand_frost"], id: \.self) { id in
                        ItemSpriteView(item: ItemCatalog.findById(id), pointSize: 26)
                    }
                    Text("Each +2 or higher").foregroundStyle(Color.shatteredMint).fontWeight(.medium)
                }
                Divider()
                Text("Add an Any wand blanket at exactly +3 from the Wandmaker. One of these three wands must qualify.")
            }.padding(12).insetPanel()
            Text("Separate blankets can match the same or different items.").foregroundStyle(.secondary)
        }
        .fixedSize(horizontal: false, vertical: true).padding(18).frame(width: 352)
    }
}
