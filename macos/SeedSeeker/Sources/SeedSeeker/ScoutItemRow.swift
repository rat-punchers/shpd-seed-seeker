// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct ScoutItemRow: View {
    let row: ScoutInventory.Row
    let world: ScoutWorld
    let selected: Bool
    let expanded: Bool
    let loading: Bool
    let select: () -> Void
    let showMap: (() -> Void)?
    let applyTrinket: (String) -> Void

    var body: some View {
        VStack(spacing: 0) {
            Button(action: select) {
                HStack(spacing: 7) {
                    ItemSpriteView(item: row.item, ringGems: world.ringGems, glow: row.drop.flatMap { itemGlow($0) },
                                   pointSize: 20, label: row.item.name)
                        .opacity(row.alternate || row.excluded || row.foundNaturally ? 0.5 : 1)
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(spacing: 5) {
                            Text(row.item.name).lineLimit(2).multilineTextAlignment(.leading)
                                .foregroundStyle(row.alternate || row.excluded ? Color.secondary : .primary)
                            if let upgrade = row.upgrade {
                                Text(upgrade).monospacedDigit().foregroundStyle(Color.seedAccent)
                            }
                        }
                        if !row.qualifiers.isEmpty {
                            Text(row.qualifiers.joined(separator: " · ")).font(.caption)
                                .foregroundStyle(.secondary).multilineTextAlignment(.leading)
                        }
                    }.frame(maxWidth: .infinity, alignment: .leading)
                    Text(row.location).font(.callout).foregroundStyle(.secondary)
                        .frame(width: 119, alignment: .leading).multilineTextAlignment(.leading)
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(Color.seedAccent)
                        .opacity(row.matched ? 1 : 0).frame(width: 16)
                    Image(systemName: expanded ? "chevron.down" : "chevron.right")
                        .font(.caption2).foregroundStyle(.secondary).frame(width: 10)
                }
                .padding(.horizontal, 11).padding(.vertical, 5)
                .frame(minHeight: 32).contentShape(Rectangle())
            }
            .buttonStyle(Rollover(radius: 0))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(row.summary)
            .accessibilityValue(expanded ? "Details expanded" : "Details collapsed")
            .accessibilityHint("Show item details")
            .contextMenu {
                Button(expanded ? "Hide Details" : "Show Details", systemImage: "info.circle", action: select)
                if let showMap { Button("Show Floor Map", systemImage: "map", action: showMap) }
                if row.offer != nil { trinketButton }
                Divider()
                Button("Copy Item Details", systemImage: "doc.on.doc", action: copy)
            }
            if expanded {
                details
            }
        }
        .background(selected || expanded ? Color.seedAccent.opacity(0.09) : .clear)
        .overlay(alignment: .leading) {
            if selected || expanded { Color.seedAccent.frame(width: 2) }
        }
        .overlay(alignment: .bottom) { Divider().padding(.leading, 38) }
    }

    private var details: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline) {
                Text([row.typeName, row.item.tier.map { "Tier \($0)" },
                      row.drop.map { "Floor \($0.depth)" }].compactMap { $0 }.joined(separator: " · "))
                Spacer()
                if row.matched {
                    Text(row.donor ? "Used for Arcane Resin" : "Matches search").foregroundStyle(Color.seedAccent)
                }
            }
            if let drop = row.drop {
                if let quest = world.quests.first(where: { $0.depth == drop.depth }) {
                    Text("\(quest.kind.giverLabel) · \(quest.variant.label)")
                }
                if drop.secret { Text("Hidden in a secret room.") }
                if let offer = row.offer {
                    Text("Magical Catalyst · Choice \(offer) of 4")
                }
                switch drop.accessibility {
                case let .choice(group, option):
                    Text("Only one option in group \(ScoutChoiceStatus.letter(group)) is available. This is option \(option + 1).")
                case let .scenarios(group, _):
                    Text("Available in some outcomes of scenario \(ScoutChoiceStatus.letter(group)).")
                case .independent: EmptyView()
                }
            } else if row.item.kind == .artifact {
                Text("Starting artifact order. Finding an artifact removes it from later draws.")
            } else {
                Text("Order after the four initial trinket choices.")
            }
            HStack {
                if let showMap { Button("Show Map", systemImage: "map", action: showMap) }
                if row.offer != nil { trinketButton }
                Spacer()
                Button("Copy", systemImage: "doc.on.doc", action: copy)
            }.controlSize(.small)
        }
        .font(.callout).textSelection(.enabled)
        .padding(.leading, 38).padding(.trailing, 12).padding(.vertical, 8)
    }

    private var trinketButton: some View {
        Button(row.applied ? "Remove Trinket" : "Apply at +3") { applyTrinket(row.item.id) }
            .disabled(loading)
    }

    private func copy() {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(world.seed + " · " + row.summary, forType: .string)
    }
}

struct TrinketMenu: View {
    let world: ScoutWorld
    let loading: Bool
    let onSelect: (String) -> Void

    var body: some View {
        Menu {
            ForEach(Array(world.trinketOrder.prefix(4))) { item in
                Button { onSelect(item.id) } label: {
                    if world.selectedTrinket == item.id { Label("Remove \(item.name)", systemImage: "checkmark") }
                    else { Text("Apply \(item.name) +3") }
                }
            }
        } label: {
            Label(world.selectedTrinket == nil ? "Trinket" : "Trinket +3", systemImage: "flask")
        }
        .disabled(loading).fixedSize().help("Change the trinket applied to this seed")
    }
}
