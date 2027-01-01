// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct PresetsView: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Binding var query: SavedQuery
    @Binding var presets: [QueryPreset]
    @State private var presetName = ""
    @State private var deleteCandidate: QueryPreset?
    @State private var filter = ""
    @State private var saved = 0
    @FocusState private var naming: Bool
    @Namespace private var saveGlass

    private var trimmedName: String { presetName.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var builtInIDs: Set<UUID> { Set(BuiltInPresets.all.map(\.id)) }
    private var savedPresets: [QueryPreset] { presets.filter { !builtInIDs.contains($0.id) } }
    private var replacesPreset: Bool {
        presets.contains { $0.name.caseInsensitiveCompare(trimmedName) == .orderedSame }
    }

    var body: some View {
        NavigationStack {
            List {
                if filter.isEmpty {
                    Section {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("On your board").font(.headline).foregroundStyle(AppTheme.accent)
                            Text(query.slotCount > 0 ? FinderResults.summary(of: query) : "No requirements")
                                .font(.subheadline).lineLimit(3)
                            Text("Floor \(query.maximumDepth)").font(.caption.weight(.medium)).foregroundStyle(.secondary)
                        }
                        .padding(.vertical, 10)
                    }.listRowBackground(AppTheme.surface)
                }
                if !savedPresets.filter(matches).isEmpty {
                    Section("My presets") {
                        ForEach(savedPresets.filter(matches)) { preset in
                            HStack {
                                presetButton(preset)
                                Button("Delete", systemImage: "trash", role: .destructive) {
                                    deleteCandidate = preset
                                }
                                .labelStyle(.iconOnly)
                                .buttonStyle(.borderless)
                                .accessibilityLabel("Delete \(preset.name)")
                            }
                            .swipeActions {
                                Button("Delete", role: .destructive) { deleteCandidate = preset }
                            }
                            .listRowBackground(AppTheme.surface)
                        }
                    }
                }
                Section("Built-in searches") {
                    ForEach(BuiltInPresets.all.filter(matches)) { preset in
                        presetButton(preset)
                            .listRowBackground(AppTheme.surface)
                    }
                }
            }
            .searchable(text: $filter, prompt: "Preset or item")
            .overlay {
                if !filter.isEmpty && !(savedPresets + BuiltInPresets.all).contains(where: matches) {
                    ContentUnavailableView.search(text: filter)
                }
            }
            .confirmationDialog("Delete this preset?", isPresented: Binding(
                get: { deleteCandidate != nil }, set: { if !$0 { deleteCandidate = nil } }
            ), titleVisibility: .visible, presenting: deleteCandidate) { preset in
                Button("Delete \(preset.name)", role: .destructive) { remove(preset) }
            }
            .scrollContentBackground(.hidden)
            .background(AppTheme.background)
            .safeAreaBar(edge: .bottom) { saveBar }
            .sensoryFeedback(.success, trigger: saved)
            .navigationTitle("Presets")
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }

    /// Naming is the only step, so Save buds off the field once there is a
    /// name and folds back into it after saving.
    private var saveBar: some View {
        GlassEffectContainer(spacing: 10) {
            HStack(spacing: 10) {
                TextField("Save this search as…", text: $presetName)
                    .submitLabel(.done)
                    .onSubmit(savePreset)
                    .focused($naming)
                    .padding(.horizontal, 20)
                    .frame(minHeight: 52)
                    .contentShape(.capsule)
                    .onTapGesture { naming = true }
                    .navigationGlass(.regular.tint(naming ? AppTheme.accent.opacity(0.1) : nil).interactive(), in: .capsule)
                    .glassEffectID("name", in: saveGlass)
                if !trimmedName.isEmpty {
                    Button(action: savePreset) {
                        HStack(spacing: 8) {
                            Text(replacesPreset ? "Update" : "Save")
                                .contentTransition(.interpolate)
                            Image(systemName: "checkmark").font(.subheadline.weight(.semibold))
                        }
                        .font(.headline)
                        .foregroundStyle(.primary)
                        .padding(.horizontal, 20)
                        .frame(minHeight: 52)
                        .contentShape(.capsule)
                        .navigationGlass(.regular.tint(AppTheme.accent.opacity(0.14)).interactive(), in: .capsule)
                        .glassEffectID("save", in: saveGlass)
                        .glassEffectTransition(.matchedGeometry)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Save current query")
                    .accessibilityHint(replacesPreset ? "Replaces the preset with this name" : "")
                }
            }
            .animation(AppTheme.glassSpring(reduceMotion), value: trimmedName.isEmpty)
            .animation(AppTheme.glassSpring(reduceMotion), value: replacesPreset)
            .animation(AppTheme.glassSpring(reduceMotion), value: naming)
        }
        .padding(.horizontal, 20)
        .padding(.top, 12)
        .padding(.bottom, 10)
    }

    private func presetButton(_ preset: QueryPreset) -> some View {
        Button {
            query = preset.query.loadedForBoard()
            dismiss()
        } label: {
            HStack(spacing: 14) {
                let first = preset.query.requirements.first(where: { $0.item != nil })?.item
                ZStack {
                    if let first {
                        ItemSpriteView(item: first, pointSize: 36)
                    } else {
                        Image(systemName: "square.stack.3d.up").foregroundStyle(AppTheme.accent)
                    }
                }
                .frame(width: 54, height: 54)
                .background(AppTheme.raised, in: .rect(cornerRadius: 16))
                VStack(alignment: .leading, spacing: 5) {
                    Text(preset.name).font(.headline)
                    Text("\(preset.query.slotCount) \(preset.query.slotCount == 1 ? "requirement" : "requirements") · Floor \(preset.query.maximumDepth)")
                        .font(.subheadline).foregroundStyle(.secondary)
                }
                .multilineTextAlignment(.leading)
                .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.secondary)
            }
            .padding(.vertical, 7)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityHint("Load this search")
    }

    private func matches(_ preset: QueryPreset) -> Bool {
        filter.isEmpty || preset.name.localizedCaseInsensitiveContains(filter)
            || FinderResults.summary(of: preset.query).localizedCaseInsensitiveContains(filter)
    }

    private func remove(_ preset: QueryPreset) {
        withAnimation(AppTheme.glassSpring(reduceMotion)) {
            presets.removeAll { $0.id == preset.id }
        }
    }

    private func savePreset() {
        guard !trimmedName.isEmpty else { return }
        withAnimation(AppTheme.glassSpring(reduceMotion)) {
            if let index = presets.firstIndex(where: {
                $0.name.caseInsensitiveCompare(trimmedName) == .orderedSame
            }) {
                presets[index].query = query
            } else {
                presets.append(QueryPreset(name: trimmedName, query: query))
            }
            presetName = ""
        }
        naming = false
        saved += 1
    }
}
