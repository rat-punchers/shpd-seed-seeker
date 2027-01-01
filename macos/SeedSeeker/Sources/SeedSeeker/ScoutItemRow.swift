import SeedSeekerKit
import SwiftUI

/// The catalyst is one floor entry; the seed's deck determines its card order.
struct TrinketScoutRow: View {
    let catalyst: ScoutItem
    let order: [CatalogItem]
    let selectedTrinket: String?
    let loading: Bool
    let onSelect: (String) -> Void
    let matchedIDs: Set<String>
    let transmutedTrinkets: Set<Int>
    private let catalystArt = CatalogItem(id: "trinket_catalyst", name: "Magical Catalyst",
                                          kind: .trinket, spriteIndex: 70)

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                ItemSpriteView(item: catalystArt)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Magical Catalyst").font(.headline)
                    Text(catalyst.source.label + (catalyst.secret ? " · Secret room" : ""))
                        .font(.caption).foregroundStyle(.secondary)
                    switch catalyst.accessibility {
                    case .independent:
                        EmptyView()
                    case .choice:
                        EmptyView()
                    case .scenarios(let group, _):
                        Label("Only in some outcomes of scenario group \(ScoutChoiceStatus.letter(group))", systemImage: "arrow.triangle.branch")
                            .font(.caption2).foregroundStyle(.secondary)
                    }
                }
                Spacer(minLength: 0)
                ScoutChoiceChip(accessibility: catalyst.accessibility)
            }
            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 3) {
                ForEach(Array(order.prefix(4))) { item in
                    let applied = selectedTrinket == item.id
                    let matched = matchedIDs.contains(item.id)
                    Button { onSelect(item.id) } label: {
                        HStack(spacing: 6) {
                            ItemSpriteView(item: item, pointSize: 21)
                            Text(item.name).font(.callout).lineLimit(2)
                            Spacer(minLength: 0)
                            if applied { Text("+3").fontWeight(.semibold).foregroundStyle(Color.shatteredYellow) }
                            if applied || matched {
                                Image(systemName: applied ? "checkmark.circle.fill" : "checkmark")
                                    .foregroundStyle(Color.seedAccent)
                            }
                        }
                        .padding(.horizontal, 5).frame(minHeight: 27)
                        .background(applied ? Color.seedAccent.opacity(0.12) : .clear, in: RoundedRectangle(cornerRadius: 5))
                    }
                    .buttonStyle(Rollover(radius: 5)).disabled(loading)
                    .help(applied ? "Remove \(item.name)" : "Apply \(item.name) at +3")
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(item.name + (applied ? ", applied at +3" : "") + (matched ? ", matches requirement" : ""))
                    .accessibilityValue(applied ? "Selected" : "Not selected")
                }
            }
            .background(GeometryReader { geometry in
                Color.clear.preference(key: ScoutOfferFrame.self, value: geometry.frame(in: .named("scout-manifest")))
            })
            Text("Transmutation order · 1–13").font(.caption).foregroundStyle(.secondary)
            GeometryReader { geometry in
                let size = max(1, min(24, Int((geometry.size.width - 24) / 13)))
                HStack(spacing: 2) {
                    ForEach(Array(order.dropFirst(4).enumerated()), id: \.element.id) { index, item in
                        let matched = transmutedTrinkets.contains(index)
                        let label = "Transmutation #\(index + 1): \(item.name)" + (matched ? ", matches requirement" : "")
                        ItemSpriteView(item: item, pointSize: max(1, size - 4), label: label)
                            .frame(width: CGFloat(size), height: CGFloat(size))
                            .background(matched ? Color.shatteredMint.opacity(0.12) : Color.clear, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(matched ? Color.shatteredMint : Color.clear, lineWidth: 1))
                            .frame(maxWidth: .infinity).help(label)
                    }
                }
            }.frame(height: 24)
        }.padding(.vertical, 6)
    }
}

struct ScoutItemRow: View {
    let item: ScoutItem
    /// The scouted run's gems: this row shows an item that seed actually
    /// holds, so a ring must be drawn in the gem that run gave its class.
    let ringGems: RingGems
    let matches: Bool
    /// A matched wand the Arcane Resin requirement consumes rather than keeps.
    let resinDonor: Bool

    var body: some View {
        HStack(alignment: .center, spacing: 10) {
            ItemSpriteView(item: item.item, ringGems: ringGems,
                           glow: itemGlow(item), pointSize: 26, label: item.item.name)
                .padding(.top, 1)
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(item.item.name).fontWeight(matches ? .semibold : .regular)
                    if item.displayedUpgrade > 0 {
                        Text("+\(item.displayedUpgrade)").font(.caption.bold())
                            .foregroundStyle(Color.shatteredYellow)
                    }
                    if item.cursed {
                        Text("cursed").font(.caption2.bold()).foregroundStyle(.red)
                    }
                    if item.secret {
                        Text("secret").font(.caption2.bold()).foregroundStyle(Color.shatteredYellow)
                            .help("Hidden in a secret room — search to reveal it")
                    }
                }
                HStack(spacing: 6) {
                    if let effect = item.effect {
                        Text(effect).foregroundStyle(ItemCatalog.cursesFor(item.item.kind).contains(effect) ? Color.red : Color.seedAccent)
                        Text("·").foregroundStyle(.tertiary)
                    }
                    Text(item.source.label).foregroundStyle(.secondary)
                }.font(.caption)
                accessibilityNote
            }
            Spacer(minLength: 0)
            VStack(alignment: .trailing, spacing: 5) {
                if matches && resinDonor {
                    Label { Text("Match") } icon: { ItemSpriteIcon(item: arcaneResinItem) }
                        .font(.caption.bold()).foregroundStyle(Color.resinDonor)
                        .padding(.horizontal, 7).padding(.vertical, 2)
                        .background(Color.resinDonorTint.opacity(0.14), in: Capsule())
                        .overlay(Capsule().strokeBorder(Color.resinDonorTint.opacity(0.4)))
                        .help("Arcane Resin donor match")
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel("Arcane Resin donor match")
                } else if matches {
                    Label("Match", systemImage: "checkmark")
                        .font(.caption.bold()).foregroundStyle(Color.shatteredMint)
                        .help("Selected as part of a jointly obtainable requirement match")
                }
                ScoutChoiceChip(accessibility: item.accessibility)
            }
        }
        .padding(.vertical, 1)
    }

    @ViewBuilder private var accessibilityNote: some View {
        switch item.accessibility {
        case .independent:
            EmptyView()
        case .choice:
            EmptyView()
        case .scenarios(let group, _):
            Label("Only in some outcomes of scenario group \(ScoutChoiceStatus.letter(group))", systemImage: "arrow.triangle.branch")
                .font(.caption2).foregroundStyle(.secondary)
        }
    }
}

struct ScoutChoiceChip: View {
    let accessibility: ScoutAccessibility
    var body: some View {
        if case let .choice(group, option) = accessibility {
            let note = "Choice group \(ScoutChoiceStatus.letter(group)), option \(option + 1). Only one option from this group can be taken."
            Label(ScoutChoiceStatus.letter(group), systemImage: "arrow.triangle.branch")
                .font(.caption.bold()).foregroundStyle(.secondary)
                .padding(.horizontal, 7).padding(.vertical, 2)
                .background(Color.secondary.opacity(0.1), in: Capsule())
                .help(note).accessibilityLabel(note)
        }
    }
}

struct ArtifactScoutDeck: View {
    let world: ScoutWorld
    let matches: ScoutMatches?
    var body: some View {
        let entries = world.startingArtifactDeck(matches: matches)
        if !entries.isEmpty {
            GeometryReader { geometry in
                let size = max(1, min(36, Int((geometry.size.width - CGFloat(entries.count - 1) * 2) / CGFloat(entries.count))))
                HStack(spacing: 2) {
                    ForEach(entries) { entry in
                        ItemSpriteView(item: entry.item, pointSize: max(1, size - 4), label: entry.accessibilityLabel)
                            .padding(2).frame(width: CGFloat(size))
                            .background(entry.matched ? Color.shatteredMint.opacity(0.14) : Color.clear, in: RoundedRectangle(cornerRadius: 6))
                            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(entry.matched ? Color.shatteredMint : Color.clear))
                            .opacity(entry.availableInDungeon ? 0.3 : 1)
                            .help(entry.accessibilityLabel).accessibilityElement(children: .ignore).accessibilityLabel(entry.accessibilityLabel)
                            .frame(maxWidth: .infinity)
                    }
                }
            }.frame(height: 36)
        }
    }
}
