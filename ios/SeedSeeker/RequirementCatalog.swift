// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit

/// Each hit uses the core draft that offered it. Searching across categories
/// leaves the current draft alone until the user chooses a result.
struct RequirementCatalogIndex {
    let families: [RequirementSheet]

    init(sheet: RequirementSheet) {
        families = sheet.form.category.options.compactMap { option in
            guard let key = option.value else { return nil }
            return key == sheet.form.category.value ? sheet : sheet.changing(.category(key))
        }
    }

    func matches(_ text: String) -> [(source: RequirementSheet, items: [SheetOption])] {
        let words = text.split(whereSeparator: \.isWhitespace).map(String.init)
        return families.compactMap { family in
            let items = family.form.item.options.filter { option in
                (option.isCatalogItem || option.isArcaneResin) && words.allSatisfy { option.label.localizedStandardContains($0) }
            }
            return items.isEmpty ? nil : (family, items)
        }
    }
}

struct RequirementCatalog: View {
    @Binding var sheet: RequirementSheet
    @Binding var text: String
    let pickResin: (RequirementSheet) -> Void
    let showDetails: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var typeSize
    @Namespace private var selectorGlass
    @State private var index: RequirementCatalogIndex?
    private var form: SheetForm { sheet.form }
    private var filtering: Bool { !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField("Search all items", text: $text)
                    .autocorrectionDisabled()
                    .textInputAutocapitalization(.never)
                    .submitLabel(.search)
                    .onChange(of: filtering) { _, now in
                        if now { index = RequirementCatalogIndex(sheet: sheet) }
                    }
                if !text.isEmpty {
                    Button {
                        text = ""
                    } label: {
                        Image(systemName: "xmark.circle.fill").frame(width: 44, height: 44)
                    }
                    .accessibilityLabel("Clear item search")
                }
            }
            .padding(.leading, 14)
            .frame(minHeight: 46)
            .background(AppTheme.raised, in: .capsule)
            .padding(.horizontal, 18)
            .padding(.vertical, 6)
            if !filtering { itemSelectors }
            ScrollView {
                if filtering, let index {
                    let matches = index.matches(text)
                    if matches.isEmpty { ContentUnavailableView.search(text: text) }
                    ForEach(matches, id: \.source.form.category.value) { match in
                        grid(match.items, source: match.source, title: match.source.form.category.selected?.label)
                    }
                } else {
                    ForEach(form.item.sections) { section in
                        let items = section.options.filter(\.isCatalogItem)
                        if !items.isEmpty { grid(items, source: sheet, title: section.title) }
                    }
                }
            }
            .id(filtering ? text : form.category.value)
            .scrollDismissesKeyboard(.interactively)
            .scrollEdgeEffectStyle(.soft, for: .vertical)
            .sensoryFeedback(.selection, trigger: form.item.value)
        }
    }

    private func grid(_ items: [SheetOption], source: RequirementSheet, title: String?) -> some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: typeSize.isAccessibilitySize ? 158 : 100), spacing: 10)], spacing: 10) {
            Section {
                ForEach(items) { option in itemCard(option, source: source) }
            } header: {
                if let title {
                    Text(title).font(.subheadline.bold()).foregroundStyle(AppTheme.lavender)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .accessibilityAddTraits(.isHeader)
                }
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 8)
    }

    private func send(_ change: SheetChange) {
        if let next = sheet.changing(change) { sheet = next }
    }

    private var itemSelectors: some View {
        VStack(spacing: 0) {
            ScrollView(.horizontal, showsIndicators: false) {
                GlassEffectContainer(spacing: 8) {
                    HStack(spacing: 8) {
                        ForEach(form.category.options) { option in
                            choice(option.label, id: "kind-\(option.id)", lens: "family",
                                   selected: form.category.value == option.value) {
                                send(.category(option.value ?? ""))
                            }
                        }
                    }
                }
                .padding(.horizontal, 18)
                .padding(.vertical, 10)
            }
            .scrollClipDisabled()
            ScrollView(.horizontal, showsIndicators: false) {
                GlassEffectContainer(spacing: 7) {
                    HStack(spacing: 7) {
                        // The wildcard and Arcane Resin lead the item row; the
                        // catalog's own items are the grid below.
                        ForEach(form.item.options.filter { !$0.isCatalogItem }) { option in
                            if option.isArcaneResin {
                                choice(option.label, id: "resin", lens: "resin", selected: false) { pickResin(sheet) }
                            } else {
                                choice(option.label, id: "any", lens: "any",
                                       selected: !form.resinPicked && form.item.value == nil) {
                                    send(.item(nil))
                                }
                            }
                        }
                        if form.weaponType.visible {
                            ForEach(form.weaponType.options) { option in
                                choice(option.label, id: "subkind-\(option.id)", lens: "weapon-kind",
                                       selected: form.weaponType.value == option.value) {
                                    send(.weaponType(option.value ?? ""))
                                }
                            }
                        }
                    }
                }
                .padding(.horizontal, 18)
                .padding(.top, 4)
                .padding(.bottom, 12)
            }
            .scrollClipDisabled()
        }
    }

    private func itemCard(_ option: SheetOption, source: RequirementSheet) -> some View {
        let selected = !form.resinPicked && form.item.value == option.value
        return Button {
            if option.isArcaneResin {
                pickResin(source)
                return
            }
            guard let next = source.changing(.item(option.value)) else { return }
            withAnimation(AppTheme.glassSpring(reduceMotion)) {
                sheet = next
                if filtering {
                    text = ""
                    showDetails()
                }
            }
        } label: {
            VStack(spacing: 9) {
                Group {
                    if option.isArcaneResin {
                        ReportSpriteView(spriteIndex: 317, icon: nil, pointSize: 40)
                    } else {
                        ItemSpriteView(item: option.value.flatMap { ItemCatalog.findById($0) }, pointSize: 40)
                    }
                }
                .frame(height: 48)
                .scaleEffect(selected && !reduceMotion ? 1.14 : 1)
                .offset(y: selected && !reduceMotion ? -2 : 0)
                Text(option.label)
                    .font(.caption.weight(.medium))
                    .lineLimit(typeSize.isAccessibilitySize ? nil : 3)
                    .multilineTextAlignment(.center)
                    .frame(minHeight: 32)
            }
            .frame(maxWidth: .infinity, minHeight: 106)
            .padding(7)
            // The chosen item lifts out of the catalog into tinted glass.
            .background(selected ? .clear : AppTheme.surface,
                        in: .rect(cornerRadius: 18))
            .glassEffect(selected ? .regular.tint(AppTheme.accent.opacity(0.2)).interactive() : .identity,
                         in: .rect(cornerRadius: 18))
            .overlay {
                RoundedRectangle(cornerRadius: 18)
                    .strokeBorder(selected ? AppTheme.accent.opacity(0.55) : Color.white.opacity(0.035), lineWidth: 1)
            }
            .overlay(alignment: .topTrailing) {
                if selected {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundStyle(AppTheme.accent)
                        .padding(8)
                        .transition(.scale.combined(with: .opacity))
                }
            }
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? [.isSelected] : [])
    }

    /// Each row's selection is one lens of tinted glass that slides to the
    /// chosen capsule instead of re-tinting it in place.
    private func choice(_ text: String, id: String, lens: String, selected: Bool,
                        action: @escaping () -> Void) -> some View {
        Button {
            withAnimation(AppTheme.glassSpring(reduceMotion)) { action() }
        } label: {
            Text(text).font(.subheadline.weight(.medium))
                .fixedSize().padding(.horizontal, 16).frame(minHeight: 44)
                .foregroundStyle(selected ? Color.primary : Color.primary.opacity(0.8))
                .contentShape(.capsule)
                .glassChoice(id, selected: selected, lens: lens, in: selectorGlass)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? [.isSelected] : [])
    }
}
