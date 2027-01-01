// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct PresetLibrary: View {
    let model: ScoutViewModel
    let presets: [QueryPreset]
    let draft: SavedQuery
    let onApply: (QueryPreset) -> Void
    let onScout: (String) -> Void
    let canReturn: Bool
    let onReturn: () -> Void
    let onDelete: (QueryPreset) -> Void
    @State private var savedOnly = false
    @State private var filter = ""
    @State private var deleting: QueryPreset?
    @State private var sharing: QueryPreset?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                if canReturn {
                    Button("Back to session", systemImage: "chevron.left", action: onReturn)
                        .buttonStyle(.borderless).keyboardShortcut("[")
                }
                Text("Scout a seed").font(.title3.weight(.semibold))
                SeedEntry(model: model, onScout: onScout)
                Divider().padding(.vertical, 3)
                library
            }.padding(18).frame(maxWidth: 900).frame(maxWidth: .infinity)
        }
        .onChange(of: presets.isEmpty) { if presets.isEmpty { savedOnly = false } }
        .onChange(of: savedOnly) { filter = "" }
        .sheet(item: $sharing) { ShareQuerySheet(query: $0.query, resultsQuery: nil, count: 0) }
        .confirmationDialog("Delete this saved preset?", isPresented: Binding(
            get: { deleting != nil }, set: { if !$0 { deleting = nil } }), titleVisibility: .visible, presenting: deleting
        ) { preset in
            Button("Delete Preset", role: .destructive) { onDelete(preset) }
        } message: { Text($0.name) }
    }

    private var library: some View {
        let visible = savedOnly ? presets.filter {
            filter.isEmpty || $0.name.localizedStandardContains(filter) ||
                $0.query.requirements.contains { row in row.item?.name.localizedStandardContains(filter) == true }
        } : BuiltInPresets.all
        return VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .center) {
                Text("Search presets").font(.title3.weight(.semibold))
                Spacer()
                if !presets.isEmpty {
                    Picker("Presets", selection: $savedOnly) {
                        Text("Included").tag(false)
                        Text("Saved (\(presets.count))").tag(true)
                    }.labelsHidden().pickerStyle(.segmented).fixedSize()
                }
            }
            if savedOnly {
                TextField("Find a saved preset by name or item", text: $filter)
                    .textFieldStyle(.roundedBorder)
                if visible.isEmpty { Text("No matching presets").foregroundStyle(.secondary) }
            }
            LazyVStack(spacing: 0) {
                ForEach(visible) { preset in
                    PresetRow(preset: preset, selected: preset.query == draft) { onApply(preset) }
                        .contextMenu {
                            Button("Load Preset", systemImage: "arrow.down.circle") { onApply(preset) }
                            Button("Review & Share…", systemImage: "square.and.arrow.up") { sharing = preset }
                            if savedOnly {
                                Divider()
                                Button("Delete Preset…", role: .destructive) { deleting = preset }
                            }
                        }
                    if preset.id != visible.last?.id {
                        Divider()
                    }
                }
            }
        }
    }
}

private struct PresetRow: View {
    let preset: QueryPreset
    let selected: Bool
    let apply: () -> Void
    private var query: SavedQuery { preset.query }
    private var caption: String {
        switch preset.id {
        case BuiltInPresets.disintegrate.id:
            "Three Disintegration wands and a Ring of Energy"
        case BuiltInPresets.guerillaAssassin.id:
            "An early Blooming blade and Camouflage armor"
        case BuiltInPresets.ringOfWealth.id:
            "A +4 ring and a dark garden on floor 17"
        case BuiltInPresets.necromancer.id:
            "Corruption and the Wandmaker’s Corpse Dust quest"
        case BuiltInPresets.bloodBerserker.id:
            "A Vampiric weapon, Thorns armor and a blood chalice"
        default:
            "\(query.slotCount) requirement\(query.slotCount == 1 ? "" : "s")"
        }
    }

    var body: some View {
        Button(action: apply) {
            HStack(spacing: 9) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(preset.id == BuiltInPresets.disintegrate.id ? "Disintegrate" : preset.name)
                        .font(.body.weight(.medium)).lineLimit(1)
                    Text(caption).font(.callout).foregroundStyle(.secondary).lineLimit(2)
                }
                Spacer(minLength: 0)
                HStack(spacing: 6) {
                    ForEach(Array(query.requirements.prefix(5).enumerated()), id: \.offset) { _, row in
                        if let item = row.item {
                            ItemSpriteView(item: item, pointSize: 21, label: item.name).help(item.name)
                        } else {
                            WildcardSpriteView(kind: row.kind, pointSize: 21)
                        }
                    }
                    if query.requirements.count > 5 { Text("+\(query.requirements.count - 5)").font(.caption) }
                }.fixedSize()
                Label("F\(query.maximumDepth)", systemImage: "square.stack.3d.down.right")
                    .font(.callout.monospacedDigit().weight(.medium))
                    .foregroundStyle(Color.shatteredYellow).frame(width: 59, alignment: .trailing)
                    .accessibilityLabel("Through floor \(query.maximumDepth)")
                Image(systemName: selected ? "checkmark.circle.fill" : "chevron.right")
                    .font(.caption.weight(.semibold)).frame(width: 13)
                    .foregroundStyle(selected ? Color.seedAccent : Color.secondary.opacity(0.7))
            }
            .padding(.horizontal, 7).frame(minHeight: 53).contentShape(Rectangle())
            .background(selected ? Color.seedAccent.opacity(0.07) : .clear, in: RoundedRectangle(cornerRadius: 5))
        }
        .buttonStyle(Rollover(radius: 5))
        .accessibilityValue(selected ? "Loaded" : "")
        .help("Load \(preset.name) in the search builder")
    }
}
