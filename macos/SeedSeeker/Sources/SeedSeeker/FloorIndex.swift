// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct FloorIndex: View {
    @Binding var state: ScoutBrowserState
    let results: ScoutInventory.Results
    let marks: ScoutMatches?
    let jump: (Int) -> Void
    let move: (Bool) -> Void
    @FocusState private var focused: Bool

    var body: some View {
        VStack(spacing: 7) {
            HStack(spacing: 7) {
                HStack(spacing: 5) {
                    Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                    TextField("Find loot, source or floor", text: $state.filter)
                        .textFieldStyle(.plain).focused($focused)
                        .onSubmit { move(false) }
                        .onExitCommand { state.filter = ""; focused = false }
                    if !state.filter.isEmpty {
                        Button("Clear", systemImage: "xmark.circle.fill") { state.filter = ""; focused = true }
                            .buttonStyle(.plain).labelStyle(.iconOnly).foregroundStyle(.secondary)
                    }
                }
                .padding(.horizontal, 7).frame(height: 24)
                .insetPanel(radius: 6)
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(focused ? Color.seedAccent : .clear))
                .help("Find by name, source, quest, region or floor number  ⌘F")
                .background {
                    Button("Find in Seed") { focused = true }.keyboardShortcut("f").hidden()
                }
                if let marks, marks.totalRequirements > 0 {
                    Button {
                        state.matchesOnly.toggle()
                    } label: {
                        Label("\(marks.matchedRequirements)/\(marks.totalRequirements) matched",
                              systemImage: state.matchesOnly ? "checkmark.circle.fill" : "checkmark.circle")
                            .monospacedDigit().font(.callout)
                            .foregroundStyle(state.matchesOnly ? Color.onAccent : Color.seedAccent)
                            .padding(.horizontal, 9).frame(height: 24)
                            .background(state.matchesOnly ? Color.seedAccent : Color.seedAccent.opacity(0.09), in: Capsule())
                    }
                    .fixedSize().buttonStyle(.plain)
                    .help(state.matchesOnly ? "Show all items  ⇧⌘M" : "Show matching items only  ⇧⌘M")
                    .accessibilityLabel("\(marks.matchedRequirements) of \(marks.totalRequirements) conditions matched")
                    .accessibilityValue(state.matchesOnly ? "Matches only" : "All items")
                    .accessibilityAddTraits(state.matchesOnly ? .isSelected : [])
                    .keyboardShortcut("m", modifiers: [.command, .shift])
                }
                jumpMenu
            }
            HStack {
                Text("Item").frame(maxWidth: .infinity, alignment: .leading)
                Text("Source").frame(width: 119, alignment: .leading)
                Text("Match").frame(width: 39)
            }
            .font(.caption).foregroundStyle(.secondary)
            .padding(.leading, 27).padding(.trailing, 1)
        }
        .padding(.top, 8).padding(.bottom, 5).padding(.horizontal, 11)
    }

    private var jumpMenu: some View {
        Menu {
            ForEach(Region.allCases, id: \.self) { region in
                let floors = results.floors.filter { $0.isDeck == false && Region.at($0.id) == region }
                if !floors.isEmpty {
                    Section(region.rawValue) {
                        ForEach(floors) { floor in jumpButton(floor) }
                    }
                }
            }
            let decks = results.floors.filter { $0.isDeck }
            if !decks.isEmpty {
                Section("Transmutation order") {
                    ForEach(decks) { floor in jumpButton(floor) }
                }
            }
        } label: { Label("Jump", systemImage: "list.bullet") }
        .fixedSize().help("Jump to a floor or transmutation order")
        .disabled(results.floors.isEmpty)
    }

    private func jumpButton(_ floor: ScoutInventory.Floor) -> some View {
        Button { jump(floor.id) } label: {
            let title = floor.title + (floor.quest.map { " · " + $0.variant.label } ?? "")
            if floor.hasMatches { Label(title, systemImage: "checkmark.circle") }
            else { Text(title) }
        }
    }
}

struct ScoutFooter: View {
    @Binding var state: ScoutBrowserState
    let results: ScoutInventory.Results
    let move: (Bool) -> Void
    var body: some View {
        let drops = results.floors.filter { $0.isDeck == false }
        let count = drops.reduce(0) { $0 + $1.rows.count }
        let outcomes = results.floors.filter(\.isDeck).reduce(0) { $0 + $1.rows.count }
        let filtered = !state.filter.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let total = results.targets.count
        HStack(spacing: 7) {
            Group {
                if count == 0, outcomes > 0 {
                    Text("\(outcomes) \(outcomes == 1 ? "transmutation" : "transmutations")")
                } else {
                    Text("\(count) \(count == 1 ? "item" : "items") · \(drops.count) \(drops.count == 1 ? "floor" : "floors")")
                }
            }.monospacedDigit().foregroundStyle(.secondary)
            if state.filtering {
                Button("Reset") { state = ScoutBrowserState() }.buttonStyle(.borderless)
            }
            Spacer(minLength: 0)
            if total > 0 {
                if let id = state.selection, let i = results.targets.firstIndex(of: id) {
                    Text("\(i + 1) of \(total)").monospacedDigit()
                } else {
                    Text(filtered ? "Find" : "Matches")
                }
            }
            HStack(spacing: 7) {
                Button("Previous", systemImage: "chevron.up") { move(true) }
                    .help("Previous \(filtered ? "item" : "match")  ⇧⌘G")
                    .keyboardShortcut("g", modifiers: [.command, .shift])
                Divider().frame(height: 12)
                Button("Next", systemImage: "chevron.down") { move(false) }
                    .help("Next \(filtered ? "item" : "match")  ⌘G").keyboardShortcut("g")
            }
            .labelStyle(.iconOnly).buttonStyle(.borderless).navigationGroup().disabled(total == 0)
        }
        .font(.callout).padding(.horizontal, 11).frame(height: 33)
        .background(Color.inspector)
    }
}
