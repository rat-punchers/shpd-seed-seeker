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
            VStack(alignment: .leading, spacing: 22) {
                if canReturn {
                    Button("Back to session", systemImage: "chevron.left", action: onReturn)
                        .buttonStyle(.link).keyboardShortcut("[")
                }
                VStack(alignment: .leading, spacing: 19) {
                    VStack(alignment: .leading, spacing: 7) {
                        Text("Scout a seed")
                            .font(.system(size: 35, weight: .bold, design: .serif))
                        Text("Explore floor maps, loot and quest rewards.")
                            .font(.system(size: 14)).foregroundStyle(Color.white.opacity(0.86))
                    }
                    .foregroundStyle(.white)
                    SeedEntry(model: model, onScout: onScout, featured: true)
                        .frame(maxWidth: 346)
                }
                .padding(.horizontal, 31).padding(.vertical, 25)
                .frame(maxWidth: .infinity, minHeight: 225, alignment: .leading)
                .background { Moonrise() }
                .clipShape(RoundedRectangle(cornerRadius: 18))
                library
            }.padding(25).frame(maxWidth: 1_120).frame(maxWidth: .infinity)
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
                VStack(alignment: .leading, spacing: 4) {
                    Text("Search presets").font(.system(size: 21, weight: .bold))
                    Text("Choose a preset to load its requirements in the builder.")
                        .foregroundStyle(.secondary)
                }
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
                    .textFieldStyle(.roundedBorder).controlSize(.large)
                if visible.isEmpty { ContentUnavailableView.search(text: filter) }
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
                        Divider().padding(.leading, 73)
                    }
                }
            }
            .insetPanel(radius: 14)
        }
    }
}

private struct PresetRow: View {
    let preset: QueryPreset
    let selected: Bool
    let apply: () -> Void
    private var query: SavedQuery { preset.query }
    private var feature: (symbol: String, color: Color, caption: String) {
        switch preset.id {
        case BuiltInPresets.disintegrate.id:
            ("bolt.fill", Color(rgb: 0x9457ea), "Three Disintegration wands and a Ring of Energy")
        case BuiltInPresets.guerillaAssassin.id:
            ("leaf.fill", Color(rgb: 0x299676), "An early Blooming blade and Camouflage armor")
        case BuiltInPresets.ringOfWealth.id:
            ("crown.fill", Color(rgb: 0xd28b27), "A +4 ring and a dark garden on floor 17")
        case BuiltInPresets.necromancer.id:
            ("moon.stars.fill", Color(rgb: 0x557bd5), "Corruption and the Wandmaker’s Corpse Dust quest")
        case BuiltInPresets.bloodBerserker.id:
            ("drop.fill", Color(rgb: 0xd54a65), "A Vampiric weapon, Thorns armor and a blood chalice")
        default:
            ("bookmark.fill", .iris, "\(query.slotCount) requirement\(query.slotCount == 1 ? "" : "s")")
        }
    }

    var body: some View {
        Button(action: apply) {
            HStack(spacing: 14) {
                Image(systemName: feature.symbol)
                    .font(.system(size: 19, weight: .semibold))
                    .foregroundStyle(feature.color)
                    .frame(width: 42, height: 42)
                    .background(feature.color.opacity(0.13), in: RoundedRectangle(cornerRadius: 11))
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 4) {
                    Text(preset.id == BuiltInPresets.disintegrate.id ? "Disintegrate" : preset.name)
                        .font(.system(size: 15, weight: .semibold)).lineLimit(1)
                    Text(feature.caption).font(.callout).foregroundStyle(.secondary).lineLimit(2)
                }
                Spacer(minLength: 0)
                HStack(spacing: 6) {
                    ForEach(Array(query.requirements.prefix(5).enumerated()), id: \.offset) { _, row in
                        if let item = row.item {
                            ItemSpriteView(item: item, pointSize: 24, label: item.name).help(item.name)
                        } else {
                            WildcardSpriteView(kind: row.kind, pointSize: 24)
                        }
                    }
                    if query.requirements.count > 5 { Text("+\(query.requirements.count - 5)").font(.caption) }
                }.fixedSize()
                Label("F\(query.maximumDepth)", systemImage: "square.stack.3d.down.right")
                    .font(.callout.monospacedDigit().weight(.medium))
                    .foregroundStyle(.secondary).frame(width: 62, alignment: .trailing)
                    .accessibilityLabel("Through floor \(query.maximumDepth)")
                Image(systemName: selected ? "checkmark.circle.fill" : "chevron.right")
                    .font(.body.bold()).frame(width: 20)
                    .foregroundStyle(selected ? Color.iris : Color.secondary.opacity(0.7))
            }
            .padding(.horizontal, 17).frame(minHeight: 69)
            .background(selected ? Color.iris.opacity(0.07) : .clear, in: RoundedRectangle(cornerRadius: 13))
        }
        .buttonStyle(Rollover(radius: 13))
        .accessibilityValue(selected ? "Loaded" : "")
        .help("Load \(preset.name) in the search builder")
    }
}
