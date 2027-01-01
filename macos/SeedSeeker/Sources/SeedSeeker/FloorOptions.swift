// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct FloorOptions: View {
    @Binding var query: SavedQuery
    @State private var editing: Selection?
    private struct Selection: Identifiable {
        let id = UUID()
        let floor: FloorRequirement
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 11) {
            HStack {
                FloorFeelingSpriteView(feeling: .dark)
                Text("Ring of Wealth farming").font(.headline)
            }
            SettingsCaption("Require a dark floor with a garden or secret garden.")
            HStack {
                ForEach(FloorRequirement.farmingFloors, id: \.self) { depth in
                    let existing = query.floorRequirements.first { $0.depth == depth }
                    Toggle("Floor \(depth)", isOn: Binding(
                        get: { existing?.isFarming == true },
                        set: { _ in query.toggleFarmingFloor(depth) }))
                        .toggleStyle(.button)
                        .disabled(existing?.isFarming == false)
                        .help(existing?.isFarming == false ? "Edit the existing floor filter below." : "Toggle farming on floor \(depth)")
                }
            }
            ForEach(query.floorRequirements, id: \.depth) { floor in
                HStack {
                    Button {
                        editing = Selection(floor: floor)
                    } label: {
                        Label(floor.summary, systemImage: "slider.horizontal.3")
                            .multilineTextAlignment(.leading).font(.callout)
                            .fixedSize(horizontal: false, vertical: true)
                    }.buttonStyle(.plain).help("Edit floor \(floor.depth)")
                    Spacer()
                    Button("Remove", systemImage: "xmark.circle.fill") { query.floorRequirements.removeAll { $0.depth == floor.depth } }
                        .labelStyle(.iconOnly).buttonStyle(.borderless)
                        .accessibilityLabel("Remove floor \(floor.depth) requirement")
                }
                .padding(9).background(Color.inspector, in: RoundedRectangle(cornerRadius: 8))
            }
            Button("Add a floor filter…", systemImage: "plus") {
                if let first = FloorEditor.depths(excluding: query.floorRequirements).first {
                    editing = Selection(floor: FloorRequirement(depth: first))
                }
            }
            .disabled(FloorEditor.depths(excluding: query.floorRequirements).isEmpty)
        }
        .sheet(item: $editing) { selection in
            FloorEditor(query: $query, floor: selection.floor)
        }
    }
}

struct FloorEditor: View {
    @Binding var query: SavedQuery
    @State var floor: FloorRequirement
    @State private var filter = ""
    @State private var any = false
    @Environment(\.dismiss) private var dismiss
    private let originalDepth: Int

    init(query: Binding<SavedQuery>, floor: FloorRequirement) {
        _query = query
        _floor = State(initialValue: floor)
        originalDepth = floor.depth
    }

    static func depths(excluding floors: [FloorRequirement]) -> [Int] {
        let used = Set(floors.map(\.depth))
        return (1...SearchLimits.maxDepth).filter { $0 % 5 != 0 && !used.contains($0) }
    }

    static func save(_ floor: FloorRequirement, replacing depth: Int, in query: inout SavedQuery) {
        guard floor.isValid, floor.depth == depth || !query.floorRequirements.contains(where: { $0.depth == floor.depth }) else { return }
        query.floorRequirements.removeAll { $0.depth == depth }
        query.floorRequirements.append(floor)
        query.floorRequirements.sort { $0.depth < $1.depth }
        query.maximumDepth = max(query.maximumDepth, floor.depth)
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Label("Floor filter", systemImage: "square.grid.2x2").font(.title2.bold())
                Spacer()
                Picker("Floor", selection: $floor.depth) {
                    ForEach(Self.depths(excluding: query.floorRequirements.filter { $0.depth != originalDepth }), id: \.self) { depth in
                        Text("\(Region.at(depth).rawValue) · \(depth)").tag(depth)
                    }
                }.fixedSize()
            }.padding(18)
            Divider()
            HStack(spacing: 0) {
                VStack(alignment: .leading, spacing: 7) {
                    Text("Feeling").font(.headline).padding(.bottom, 4)
                    feeling(nil)
                    ForEach(FloorFeeling.allCases, id: \.self) { feeling($0) }
                    Spacer()
                }.padding(18).frame(width: 210).background(Color.inspector)
                Divider()
                roomBrowser
            }
            Divider()
            HStack(spacing: 13) {
                if floor.depth > query.maximumDepth {
                    Text("Extends the floor limit to \(floor.depth).")
                } else if !floor.isValid {
                    Text("Choose a feeling or room.")
                } else {
                    Text(floor.summary).lineLimit(2).help(floor.summary)
                }
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Save Filter") {
                    Self.save(floor, replacing: originalDepth, in: &query)
                    dismiss()
                }.buttonStyle(.borderedProminent).tint(Color.action).keyboardShortcut(.defaultAction).disabled(!floor.isValid)
            }.padding(16)
        }
        .background(Color.workspace).tint(Color.iris).frame(width: 708, height: 574)
    }

    private func feeling(_ value: FloorFeeling?) -> some View {
        let id = value.map { String(describing: $0) }
        let selected = floor.feeling == id
        return Button { floor.feeling = id } label: {
            HStack {
                if let value, value != .none {
                    FloorFeelingSpriteView(feeling: value).frame(width: 18)
                } else {
                    Image(systemName: value == nil ? "circle.dotted" : "square").frame(width: 18)
                }
                Text(value?.label ?? "Any feeling")
                Spacer()
                if selected { Image(systemName: "checkmark").foregroundStyle(Color.iris) }
            }
            .padding(.horizontal, 10).frame(height: 34)
            .background(selected ? Color.iris.opacity(0.12) : .clear, in: RoundedRectangle(cornerRadius: 8))
        }.buttonStyle(Rollover()).accessibilityAddTraits(selected ? .isSelected : [])
    }

    private var roomBrowser: some View {
        let rooms = EngineInfo.shared.roomTypes.filter {
            filter.isEmpty || label($0).localizedStandardContains(filter)
        }.sorted { label($0) < label($1) }
        return VStack(alignment: .leading, spacing: 11) {
            Text("Rooms on this floor").font(.headline)
            Picker("Room group", selection: $any) {
                Text("All of these (\(floor.rooms.count))").tag(false)
                Text("Any of these (\(floor.anyRooms.count))").tag(true)
            }.pickerStyle(.segmented).labelsHidden()
            Text(any ? "Require at least one selected room in addition to any required rooms."
                 : "Every selected room must appear on this floor.")
                .font(.callout).foregroundStyle(.secondary).frame(height: 31, alignment: .top)
            TextField("Find a room", text: $filter).textFieldStyle(.roundedBorder).controlSize(.large)
            if rooms.isEmpty {
                ContentUnavailableView.search(text: filter).frame(maxHeight: .infinity)
            } else {
                ScrollView {
                    LazyVGrid(columns: [GridItem(.flexible(), alignment: .leading), GridItem(.flexible(), alignment: .leading)],
                              alignment: .leading, spacing: 12) {
                        ForEach(rooms, id: \.self) { room in
                            Toggle(label(room), isOn: selection(room)).toggleStyle(.checkbox)
                        }
                    }.padding(.vertical, 6)
                }
            }
        }.padding(18)
    }

    private func selection(_ room: String) -> Binding<Bool> {
        let path = any ? \FloorRequirement.anyRooms : \FloorRequirement.rooms
        return Binding(get: { floor[keyPath: path].contains(room) }, set: { selected in
            floor[keyPath: path].removeAll { $0 == room }
            if selected { floor[keyPath: path].append(room) }
        })
    }

    private func label(_ room: String) -> String { room.replacingOccurrences(of: "_", with: " ").capitalized }
}
