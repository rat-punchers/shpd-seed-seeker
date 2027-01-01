// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

enum ItemCategory: String, CaseIterable {
    case weapon, armor, wand, ring, artifact, trinket

    var title: String {
        switch self {
        case .weapon: "Weapons"
        case .armor: "Armor"
        case .wand: "Wands"
        case .ring: "Rings"
        case .artifact: "Artifacts"
        case .trinket: "Trinkets"
        }
    }

    var item: CatalogItem? {
        let id = switch self {
        case .weapon: "greatsword"
        case .armor: "plate_armor"
        case .wand: "wand_fireblast"
        case .ring: "ring_wealth"
        case .artifact: "timekeepers_hourglass"
        case .trinket: "exotic_crystals"
        }
        return ItemCatalog.findById(id)
    }
}

struct CategoryGrid: View {
    let select: (ItemCategory) -> Void

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 3), spacing: 8) {
            ForEach(ItemCategory.allCases, id: \.self) { category in
                Button { select(category) } label: {
                    VStack(spacing: 6) {
                        ItemSpriteView(item: category.item, pointSize: 32)
                        Text(category.title).font(.callout.weight(.medium))
                    }
                    .frame(maxWidth: .infinity).frame(height: 73)
                }
                .buttonStyle(Rollover(radius: 10))
                .insetPanel(radius: 10)
                .help("Add a requirement from \(category.title)")
            }
        }
    }
}

enum Region: String, CaseIterable {
    case sewers = "Sewers", prison = "Prison", caves = "Caves"
    case city = "Dwarven City", halls = "Demon Halls"

    static func at(_ depth: Int) -> Self {
        switch depth {
        case ...5: .sewers
        case ...10: .prison
        case ...15: .caves
        case ...20: .city
        default: .halls
        }
    }
}

struct SearchOptions: View {
    @Binding var query: SavedQuery
    let controller: SearchController
    @Binding var workerCount: Int
    @AppStorage(GpuPersistence.defaultsKey) private var gpuEnabled = true
    @State private var quests = false
    @State private var rooms = false
    @State private var performance = false

    private var workerCeiling: Int { EngineInfo.availableWorkers }
    private var workers: Int { WorkerPersistence.resolve(saved: workerCount, ceiling: workerCeiling) }
    private var gpu: GpuSetting { controller.gpuSetting(enabled: gpuEnabled) }
    private var questSummary: String {
        [query.wandmakerQuest?.label, query.requireBlacksmith ? "Smith" : nil,
         query.excludeBlacksmithRewards ? "No rewards" : nil].compactMap { $0 }.joined(separator: ", ")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            depth
            VStack(spacing: 0) {
                HStack {
                    optionLabel("AutoTrinket", icon: "sparkles")
                    Spacer()
                    Toggle("AutoTrinket", isOn: $query.autoApplyTrinket)
                        .toggleStyle(.switch).controlSize(.small).labelsHidden()
                }
                .frame(height: 39)
                .help("Apply a helpful +3 trinket at the first brewing opportunity. Keep it only when the match needs it.")
                Divider()
                option("Quests", icon: "scroll", value: questSummary.isEmpty ? "Any" : questSummary,
                       expanded: $quests) { questSettings }
                Divider()
                let floors = query.floorRequirements.map { String($0.depth) }.joined(separator: ", ")
                option("Rooms and feelings", icon: "square.grid.2x2", value: floors.isEmpty ? "Any" : floors,
                       expanded: $rooms) { floorSettings }
                Divider()
                SettingsLink {
                    HStack {
                        optionLabel("Challenges", icon: "flag")
                        Spacer()
                        Text(query.challenges == 0 ? "None" : "\(query.challenges.nonzeroBitCount) active")
                            .foregroundStyle(query.challenges == 0 ? Color.secondary : Color.iris)
                        Image(systemName: "arrow.up.forward").font(.caption.bold()).foregroundStyle(.secondary)
                    }.frame(height: 39).contentShape(Rectangle())
                }.buttonStyle(.plain).help("Open challenge settings")
                if workerCeiling > 1 || gpu.isVisible {
                    Divider()
                    option("Performance", icon: "cpu", value: "\(workers) cores" + (gpu.isOn ? " · GPU" : ""),
                           expanded: $performance) { performanceSettings }
                }
            }
            .padding(.horizontal, 13)
            .insetPanel()
        }
    }

    private var depth: some View {
        VStack(spacing: 8) {
            HStack {
                Text("Floor limit").font(.headline)
                Spacer()
                Picker("Floor limit", selection: $query.maximumDepth) {
                    ForEach(FloorLimits.options, id: \.self) { floor in
                        Text("\(Region.at(floor).rawValue) · \(floor)").tag(floor)
                    }
                }.labelsHidden().fixedSize()
            }
            Slider(value: floorLimitBinding($query.maximumDepth),
                   in: 0...Double(FloorLimits.options.count - 1), step: 1)
                .accessibilityLabel("Floor limit")
                .accessibilityValue(Text("First \(query.maximumDepth) floors"))
        }
    }

    private func optionLabel(_ title: String, icon: String) -> some View {
        Label {
            Text(title).font(.body.weight(.medium))
        } icon: {
            Image(systemName: icon).foregroundStyle(Color.iris).frame(width: 17)
        }
        .fixedSize()
    }

    private func option(_ title: String, icon: String, value: String, expanded: Binding<Bool>,
                        @ViewBuilder content: () -> some View) -> some View {
        VStack(spacing: 0) {
            Button { expanded.wrappedValue.toggle() } label: {
                HStack {
                    optionLabel(title, icon: icon)
                    Spacer(minLength: 6)
                    Text(value).lineLimit(1).foregroundStyle(.secondary)
                    Image(systemName: expanded.wrappedValue ? "chevron.down" : "chevron.right")
                        .font(.caption.bold()).frame(width: 10).foregroundStyle(.secondary)
                }.frame(height: 39).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityValue(expanded.wrappedValue ? "Expanded" : "Collapsed")
            if expanded.wrappedValue {
                VStack(alignment: .leading, spacing: 10) { content() }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 4).padding(.bottom, 14)
            }
        }
    }

    @ViewBuilder private var questSettings: some View {
        Picker("Wandmaker", selection: $query.wandmakerQuest) {
            Text("Any").tag(WandmakerQuest?.none)
            ForEach(WandmakerQuest.allCases, id: \.self) { quest in
                Text(quest.label).tag(WandmakerQuest?.some(quest))
            }
        }
        Toggle("Require accessible Blacksmith", isOn: $query.requireBlacksmith)
            .disabled(query.maximumDepth >= ScoutQuestKind.blacksmith.depthRange.upperBound)
        Toggle("Exclude Smith rewards", isOn: $query.excludeBlacksmithRewards)
        SettingsCaption("Exclude the 2,000-favor item reward to save favor for reforging.")
    }

    @ViewBuilder private var floorSettings: some View {
        Text("Ring of Wealth farming floors").font(.headline)
        SettingsCaption("Require a dark floor with a garden or secret garden.")
        HStack {
            ForEach(FloorRequirement.farmingFloors, id: \.self) { depth in
                Toggle("Floor \(depth)", isOn: Binding(
                    get: { query.floorRequirements.contains { $0.depth == depth && $0.isFarming } },
                    set: { _ in query.toggleFarmingFloor(depth) }))
                    .toggleStyle(.button)
            }
        }
        ForEach(query.floorRequirements.filter { !$0.isFarming }, id: \.depth) { floor in
            HStack {
                SettingsCaption(floor.summary)
                Spacer()
                Button("Remove") { query.floorRequirements.removeAll { $0.depth == floor.depth } }
                    .accessibilityLabel("Remove floor \(floor.depth) requirement")
            }
        }
    }

    @ViewBuilder private var performanceSettings: some View {
        if workerCeiling > 1 {
            LabeledContent("Workers") { Text("\(workers) of \(workerCeiling) cores").monospacedDigit() }
            Slider(value: Binding(get: { Double(workers) }, set: {
                workerCount = WorkerPersistence.clamp(Int($0.rounded()), ceiling: workerCeiling)
            }), in: 1...Double(workerCeiling), step: 1)
            .accessibilityLabel("CPU workers")
            .accessibilityValue(Text("\(workers) of \(workerCeiling) cores"))
        }
        if gpu.isVisible { GpuSettingRow(setting: gpu, controller: controller) }
    }
}
