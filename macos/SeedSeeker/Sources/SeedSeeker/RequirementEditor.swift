// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Only the engine's current sheet supplies choices and validation. Search
/// narrows the visible list without replacing any draft fields.
struct RequirementEditor: View {
    @State var sheet: RequirementSheet
    let onCancel: () -> Void
    let onSave: (RequirementSheet) -> RequirementSheet?

    init(sheet: RequirementSheet, onCancel: @escaping () -> Void,
         onSave: @escaping (RequirementSheet) -> RequirementSheet?) {
        _sheet = State(initialValue: sheet)
        self.onCancel = onCancel
        self.onSave = onSave
    }

    var form: SheetForm { sheet.form }

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            HStack(spacing: 0) {
                if form.origin != .resin {
                    ItemBrowser(items: form.item, category: form.category.value ?? "",
                                selection: pickOptional(form.item.value) { .item($0) }) {
                        if form.weaponType.visible {
                            Picker("Weapon type", selection: pick(form.weaponType.value ?? "") { .weaponType($0) }) {
                                ForEach(form.weaponType.options) { option in
                                    Text(option.label).tag(option.value ?? "")
                                }
                            }.pickerStyle(.segmented).labelsHidden()
                        }
                    }
                    .frame(width: 250)
                    Divider()
                }
                Form {
                    if form.blanket {
                        Label("Apply all filters to one required item.", systemImage: "square.stack.3d.up")
                            .font(.callout).foregroundStyle(Color.seedAccent)
                    }
                    if form.transmutations.visible || form.selectTrinket.visible || form.tier.visible { itemOptions }
                    if form.resin.visible { resinSection }
                    if form.upgrade.visible { upgradeSection }
                    if form.stack.visible { stackSection }
                    if form.effect.visible { effectSection }
                    if form.allowExtraCopies.visible || form.excludeResin.visible || form.uncursed.visible
                        || form.source.visible || form.floorLimit.visible { placementSection }
                }
                .formStyle(.grouped)
                .scrollContentBackground(.hidden)
                .inspectorBackground()
            }
            Divider()
            footer
        }
        .background(Color.workspace)
        .tint(Color.seedAccent)
        .frame(width: form.origin == .resin ? 480 : 778, height: 540)
    }

    private var header: some View {
        HStack(spacing: 12) {
            if form.origin == .resin { ItemSpriteView(item: arcaneResinItem, pointSize: 28) }
            Text(title).font(.system(size: 14, weight: .semibold))
            Spacer(minLength: 0)
            if form.origin != .resin {
                WideSegmentedPicker(options: form.category.options.map { ($0.label, $0.value ?? "") },
                                    selection: pick(form.category.value ?? "") { .category($0) },
                                    accessibilityLabel: "Category")
                    .frame(width: 495)
            }
        }
        .padding(.horizontal, 13).frame(height: 46)
    }

    private var footer: some View {
        HStack(spacing: 12) {
            if let selected = form.item.selected {
                ItemOptionLabel(option: selected)
            }
            if let error = form.errors.first {
                Text(error).font(.callout).foregroundStyle(Color.shatteredYellow)
                    .lineLimit(2).help(form.errors.joined(separator: "\n"))
            }
            Spacer()
            Button("Cancel", action: onCancel).keyboardShortcut(.cancelAction)
            Button(form.mode == .new ? "Add Requirement" : "Save Changes") {
                if let refused = onSave(sheet) { sheet = refused }
            }
            .buttonStyle(.borderedProminent).tint(Color.action).keyboardShortcut(.defaultAction)
            .disabled(!form.canSave)
        }
        .padding(.horizontal, 13).frame(height: 46)
    }

    private var title: String {
        if form.origin == .resin { return "Arcane Resin" }
        let noun = form.blanket ? "Blanket Requirement" : "Requirement"
        return form.mode == .new ? "New \(noun)" : "Edit \(noun)"
    }

    private var itemOptions: some View {
        Section("Item") {
            if form.transmutations.visible { transmutationControls }
            if form.selectTrinket.visible {
                Toggle(form.selectTrinket.label, isOn: flag(form.selectTrinket.value) { .selectTrinket($0) })
                caption(form.selectTrinket.caption)
            }
            if form.tier.visible {
                Picker("Tier", selection: pick(form.tier.mode) { .tierMode($0) }) {
                    ForEach(form.tier.modes) { option in
                        Text(option.label).tag(option.value ?? "")
                    }
                }
                .pickerStyle(.segmented)
                if form.tier.valueVisible { valueSlider(form.tier) { .tier($0) } }
            }
        }
    }
}

private struct ItemBrowser<Filter: View>: View {
    let items: SheetPicker
    let category: String
    @Binding var selection: String?
    @ViewBuilder let filter: Filter
    @State private var search = ""
    @FocusState private var focused: Bool

    private var matching: [SheetOption] {
        let text = search.trimmingCharacters(in: .whitespacesAndNewlines)
        return items.options.filter { text.isEmpty || $0.label.localizedCaseInsensitiveContains(text) }
    }

    // The sheet uses nil for "Any". List needs a distinct non-nil row ID
    // for that choice, and a deselection should leave the draft untouched.
    private var selectedID: Binding<String?> {
        Binding(get: { items.selected?.id }, set: { id in
            if let option = items.options.first(where: { $0.id == id }) { selection = option.value }
        })
    }

    var body: some View {
        VStack(spacing: 0) {
            VStack(spacing: 7) {
                HStack {
                    Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                    TextField("Find in category", text: $search).textFieldStyle(.plain)
                        .focused($focused).onSubmit {
                            if let first = matching.first { selection = first.value; focused = false }
                        }
                    if !search.isEmpty {
                        Button { search = "" } label: { Image(systemName: "xmark.circle.fill") }
                            .buttonStyle(.plain).accessibilityLabel("Clear filter")
                    }
                }
                .padding(.horizontal, 6).frame(height: 23).insetPanel(radius: 5)
                filter
            }.padding(10)
            if matching.isEmpty {
                ContentUnavailableView.search(text: search)
            } else {
                ScrollViewReader { proxy in
                    List(matching, selection: selectedID) { option in
                        HStack {
                            ItemOptionLabel(option: option)
                            Spacer()
                            if let group = option.group { Text(group).font(.caption).foregroundStyle(.secondary) }
                        }
                        .frame(height: 26)
                        .contentShape(Rectangle())
                        .tag(option.id)
                        .listRowSeparator(.hidden)
                    }
                    .listStyle(.inset)
                    .scrollContentBackground(.hidden)
                    .onAppear { if let id = items.selected?.id { proxy.scrollTo(id) } }
                    .id(category)
                }
            }
        }
        .onChange(of: category) { search = "" }
        .background {
            Button("Find in category") { focused = true }.keyboardShortcut("f")
                .hidden().frame(width: 0, height: 0)
        }
    }
}

private struct ItemOptionLabel: View {
    let option: SheetOption

    var body: some View {
        HStack(spacing: 9) {
            if let value = option.value {
                ItemSpriteView(item: option.isArcaneResin ? arcaneResinItem : ItemCatalog.findById(value),
                               pointSize: 20)
            } else {
                Image(systemName: "square.grid.2x2").frame(width: 20).foregroundStyle(Color.seedAccent)
            }
            Text(option.label).fontWeight(.medium).lineLimit(2)
        }
    }
}
