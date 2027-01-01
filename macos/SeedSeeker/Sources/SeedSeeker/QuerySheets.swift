// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct QuerySummary: View {
    let query: SavedQuery

    private var names: String {
        let board = query.board
        let groups = board.section(blanket: false) + board.section(blanket: true)
        var labels = groups.map { group in group.chips.map(\.name).joined(separator: " or ") }
        if board.resin != nil { labels.append("Arcane Resin") }
        return labels.joined(separator: ", ")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                Text(names.isEmpty ? "Floor conditions" : names).lineLimit(2)
                Spacer()
                Text("Floor \(query.maximumDepth)").foregroundStyle(Color.seedAccent).fixedSize()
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
        VStack(alignment: .leading, spacing: 12) {
            Text("Save preset").font(.system(size: 14, weight: .medium))
            QuerySummary(query: query)
            TextField("Preset name", text: $name).textFieldStyle(.roundedBorder).focused($focused)
            if existing {
                Label("This replaces your existing preset.", systemImage: "exclamationmark.triangle")
                    .foregroundStyle(Color.seedAccent)
            }
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button(existing ? "Replace Preset" : "Save Preset") {
                    save(cleanName)
                    dismiss()
                }.primaryActionStyle().keyboardShortcut(.defaultAction).disabled(cleanName.isEmpty)
            }
        }
        .padding(16).frame(width: 414).background(Color.inspector).tint(Color.seedAccent)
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
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Share search").font(.system(size: 14, weight: .medium))
                Spacer()
                Picker("Format", selection: $format) {
                    Text("Link").tag(CopiedQuery.link)
                    Text("JSON").tag(CopiedQuery.search)
                }.pickerStyle(.segmented).labelsHidden().fixedSize()
            }
            QuerySummary(query: query)
            if let payload {
                ScrollView {
                    Text(verbatim: payload).font(.callout.monospacedDigit())
                        .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
                        .padding(12)
                }
                .frame(height: format == .link ? 92 : 218).insetPanel()
                if failed { Text("Can’t copy right now. Select the text above and try again.").foregroundStyle(Color.seedAccent) }
                Text("Shares settings only. Use Export to include results.")
                    .fixedSize(horizontal: false, vertical: true).foregroundStyle(.secondary)
                if count > 0, let resultsQuery, resultsQuery != query {
                    Label("Your \(count) results came from a different search.", systemImage: "info.circle")
                        .foregroundStyle(Color.seedAccent)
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
                    }.primaryActionStyle().keyboardShortcut(.defaultAction)
                }
            } else {
                Text(query.board.problems.first?.message ?? "Add a valid requirement to share this search.")
                    .foregroundStyle(Color.seedAccent)
                Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
            }
        }
        .padding(16).frame(width: 462).background(Color.inspector).tint(Color.seedAccent)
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
        VStack(alignment: .leading, spacing: 8) {
            Text("Blanket requirements").font(.body.weight(.medium))
            Text("A blanket filters one required item or Arcane Resin donor. All its conditions must match that item.")
            Divider()
            Text("For example, require three wands at +2 or higher. An Any wand blanket at exactly +3 from the Wandmaker means one of the three must meet both conditions.")
            Text("Separate blankets can match the same or different items.").foregroundStyle(.secondary)
        }
        .fixedSize(horizontal: false, vertical: true).padding(14).frame(width: 336)
    }
}
