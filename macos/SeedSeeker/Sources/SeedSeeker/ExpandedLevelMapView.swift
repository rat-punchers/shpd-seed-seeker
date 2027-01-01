// SPDX-License-Identifier: GPL-3.0-or-later
import AppKit
import ImageIO
import SeedSeekerKit
import SwiftUI

struct ExpandedLevelMapView: View {
    let world: ScoutWorld
    let initialDepth: Int
    let floors: [Int]
    let initialBranch: Int
    let initialSecrets: Bool
    let challenges: Int
    let changingTrinket: Bool
    let onSelectTrinket: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var selectedDepth: Int?

    private var currentDepth: Int { selectedDepth ?? initialDepth }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Label(world.seed, systemImage: "map").monospacedDigit().fontWeight(.semibold)
                    .foregroundStyle(Color.seedAccent).frame(width: 160, alignment: .leading)
                Divider().frame(height: 20)
                HStack(spacing: 4) {
                    Button { navigate(-1) } label: { floorArrow("chevron.left") }
                        .buttonStyle(.plain)
                        .help("Previous floor (K)").keyboardShortcut("k", modifiers: [])
                        .accessibilityLabel("Previous floor")
                        .disabled(floors.first == currentDepth)
                    Picker("Floor", selection: Binding(get: { currentDepth }, set: { selectedDepth = $0 })) {
                        ForEach(floors, id: \.self) { Text("Floor \($0)").tag($0) }
                    }.labelsHidden().fixedSize()
                    Button { navigate(1) } label: { floorArrow("chevron.right") }
                        .buttonStyle(.plain)
                        .help("Next floor (J)").keyboardShortcut("j", modifiers: [])
                        .accessibilityLabel("Next floor")
                        .disabled(floors.last == currentDepth)
                }
                if let feeling = world.feelings[currentDepth] { FloorFeelingSpriteView(feeling: feeling) }
                if let quest = world.quests.first(where: { $0.depth == currentDepth }) {
                    Text(quest.variant.label).font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 0)
                if !world.trinketOrder.isEmpty { Text("Trinket").font(.caption).foregroundStyle(.secondary) }
                HStack(spacing: 4) {
                    ForEach(Array(world.trinketOrder.prefix(4))) { item in
                        Button { onSelectTrinket(item.id) } label: {
                            ItemSpriteView(item: item, pointSize: 22).padding(5)
                                .background(world.selectedTrinket == item.id ? Color.shatteredMint.opacity(0.15) : .clear,
                                            in: RoundedRectangle(cornerRadius: 6))
                                .overlay(RoundedRectangle(cornerRadius: 6)
                                    .strokeBorder(world.selectedTrinket == item.id ? Color.shatteredMint : Color.secondary.opacity(0.25)))
                        }
                        .buttonStyle(.plain).disabled(changingTrinket).help(item.name)
                        .accessibilityLabel(item.name)
                        .accessibilityValue(world.selectedTrinket == item.id ? "Applied at +3" : "Not selected")
                    }
                }
                Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
            }
            .padding(.horizontal, 16).frame(height: 46)
            Divider()
            HStack(spacing: 0) {
                floorList.frame(width: 174).inspectorBackground()
                Divider()
                VStack(spacing: 12) {
                    LevelMapPanel(world: world, depth: currentDepth, challenges: challenges, animated: true,
                                  initialBranch: initialBranch, initialSecrets: initialSecrets)
                    HStack(spacing: 18) {
                        Label("Drag to pan", systemImage: "hand.draw")
                        Label("Scroll to zoom", systemImage: "plus.magnifyingglass")
                        Spacer()
                        Text("J / K   Floors     ·     I   Inspect     ·     0   Fit").monospacedDigit()
                    }
                    .font(.callout).foregroundStyle(.secondary)
                }.padding(12)
            }
        }
        .frame(minWidth: 780, idealWidth: 926, minHeight: 560, idealHeight: 650)
        .background(Color.workspace).tint(Color.seedAccent)
    }

    private var floorList: some View {
        let counts = Dictionary(grouping: world.items, by: \.depth).mapValues(\.count)
        return ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(Region.allCases, id: \.self) { region in
                        let depths = floors.filter { Region.at($0) == region }
                        if !depths.isEmpty {
                            Text(region.rawValue).font(.headline).foregroundStyle(.secondary)
                                .padding(.top, 8).padding(.bottom, 4).padding(.leading, 9)
                            ForEach(depths, id: \.self) { depth in
                                Button { selectedDepth = depth } label: {
                                    HStack(spacing: 6) {
                                        Text("F\(depth)").fontWeight(.semibold).monospacedDigit()
                                        if let feeling = world.feelings[depth] { FloorFeelingSpriteView(feeling: feeling) }
                                        Spacer()
                                        let count = counts[depth] ?? 0
                                        Text("\(count) \(count == 1 ? "item" : "items")").font(.caption)
                                    }
                                    .padding(.horizontal, 10).frame(height: 27)
                                    .foregroundStyle(depth == currentDepth ? Color.white : Color.primary)
                                    .background(depth == currentDepth ? Color.action : .clear, in: RoundedRectangle(cornerRadius: 8))
                                }
                                .buttonStyle(Rollover()).accessibilityAddTraits(depth == currentDepth ? .isSelected : [])
                                .id(depth)
                            }
                        }
                    }
                }.padding(.horizontal, 10).padding(.bottom, 12)
            }
            .onAppear { proxy.scrollTo(currentDepth) }
            .onChange(of: currentDepth) { _, depth in proxy.scrollTo(depth) }
        }
    }

    private func floorArrow(_ systemName: String) -> some View {
        Image(systemName: systemName)
            .font(.system(size: 11, weight: .medium))
            .frame(width: 24, height: 24)
            .background(.quaternary, in: RoundedRectangle(cornerRadius: 6))
            .contentShape(Rectangle())
    }

    private func navigate(_ delta: Int) {
        guard let index = floors.firstIndex(of: currentDepth), floors.indices.contains(index + delta) else { return }
        selectedDepth = floors[index + delta]
    }
}
