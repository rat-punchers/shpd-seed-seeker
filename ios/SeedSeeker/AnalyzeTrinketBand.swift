// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Catalyst trinket offers (with optional `trinketTiming` effect labels) plus
/// the 13-slot transmutation order, matching the web app's `TrinketChoiceBand`.
struct AnalyzeTrinketBand: View {
    let trinkets: SeedReportDocument.Trinkets
    let hasTiming: Bool
    let selected: String?
    let disabled: Bool
    let onSelect: (String?) -> Void
    let onInspect: (AnalyzeDetailTarget) -> Void
    @Namespace private var offerLens

    fileprivate static let cardPadding: CGFloat = 12

    private var selectedID: String { selected ?? "none" }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("Catalyst offers", systemImage: "sparkles").font(.headline).foregroundStyle(AppTheme.seed)
                Spacer()
                if let note = selectionNote {
                    Text(note)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.trailing)
                }
            }

            ScrollView(.horizontal, showsIndicators: false) {
                GlassEffectContainer(spacing: 8) {
                    HStack(spacing: 8) {
                        noTrinketChip
                        ForEach(Array(trinkets.offers.enumerated()), id: \.offset) { index, offer in
                            offerChip(offer, index: index)
                        }
                    }
                    .padding(.vertical, 2)
                }
            }
            .edgeToEdgeInCard()

            if !trinkets.transmutationOrder.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Transmutation order")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 52), spacing: 6)], spacing: 6) {
                        ForEach(Array(trinkets.transmutationOrder.enumerated()), id: \.offset) { index, ref in
                            transmutationChip(ref, step: index + 1)
                        }
                    }
                }
            }
        }
        .padding(Self.cardPadding)
        .background(AppTheme.surface, in: RoundedRectangle(cornerRadius: 12))
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .disabled(disabled)
        .opacity(disabled ? 0.65 : 1)
    }

    private var selectionNote: String? {
        guard selectedID != "none",
              let offer = trinkets.offers.first(where: { $0.id == selectedID })
        else { return "No trinket applied" }
        if hasTiming, let timing = trinkets.timing, timing.firstEffectiveDepth > 0 {
            return "\(offer.name) · Floors \(timing.firstEffectiveDepth)+"
        }
        return offer.name
    }

    private var noTrinketChip: some View {
        let on = selectedID == "none"
        return Button {
            onSelect("none")
        } label: {
            VStack(alignment: .leading, spacing: 2) {
                Text("No Trinket")
                    .font(.caption.weight(.semibold))
                    .lineLimit(1)
                if hasTiming {
                    Text("Default floors")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .glassChoice("trinket-none", selected: on, lens: "trinket", in: offerLens, shape: .rect(cornerRadius: 10))
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? [.isSelected] : [])
    }

    private func offerChip(_ offer: SeedReportDocument.ItemRef, index: Int) -> some View {
        let on = selectedID == offer.id
        let effectNote = effectLabel(at: index)
        return HStack(spacing: 6) {
            Button {
                onSelect(on ? "none" : offer.id)
            } label: {
                HStack(spacing: 8) {
                    trinketSprite(offer, size: 22)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(offer.name)
                            .font(.caption.weight(.semibold))
                            .lineLimit(1)
                        if let effectNote {
                            Text(effectNote)
                                .font(.caption2)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                    }
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(on ? [.isSelected] : [])

            Button {
                onInspect(.trinket(offer, stepNote: "Catalyst offer"))
            } label: {
                Image(systemName: "info.circle")
                    .font(.body)
                    .foregroundStyle(AppTheme.lavender)
                    .frame(width: 44, height: 44).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Inspect \(offer.name)")
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .glassChoice("trinket-\(offer.id)", selected: on, lens: "trinket", in: offerLens, shape: .rect(cornerRadius: 10))
        .overlay(alignment: .topTrailing) {
            if offer.matched {
                Circle()
                    .fill(AppTheme.accent)
                    .frame(width: 7, height: 7)
                    .offset(x: 2, y: -2)
            }
        }
    }

    private func transmutationChip(_ ref: SeedReportDocument.ItemRef, step: Int) -> some View {
        Button {
            onInspect(.trinket(ref, stepNote: "Transmutation #\(step)"))
        } label: {
            ZStack(alignment: .topLeading) {
                trinketSprite(ref, size: 28)
                    .frame(width: 52, height: 52)
                    .background(AppTheme.raised, in: RoundedRectangle(cornerRadius: 8))
                    .overlay {
                        RoundedRectangle(cornerRadius: 8)
                            .strokeBorder(
                                ref.matched ? AppTheme.accent : Color.white.opacity(0.08),
                                lineWidth: ref.matched ? 1.5 : 1
                            )
                    }
                Text("\(step)")
                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .padding(3)
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(ref.name), transmutation \(step)")
    }

    @ViewBuilder
    private func trinketSprite(_ ref: SeedReportDocument.ItemRef, size: Int) -> some View {
        if let item = ItemCatalog.findById(ref.id) {
            ItemSpriteView(item: item, pointSize: size)
        } else {
            ReportSpriteView(spriteIndex: ref.spriteIndex, icon: nil, pointSize: size)
        }
    }

    private func effectLabel(at index: Int) -> String? {
        guard hasTiming, let effects = trinkets.timing?.optionEffects,
              effects.indices.contains(index) else { return nil }
        switch effects[index] {
        case "modeled": return "Changes later floors"
        case "unmodeled": return "Changes floors, not modeled"
        case "none": return "No effect on floors"
        default: return nil
        }
    }
}

private extension View {
    /// Lets a horizontal strip scroll out to the card's edges instead of being
    /// cut off at its inner padding, while its first item still lines up.
    /// The scroll view itself does not clip, so the glass chips keep their
    /// full height; the card's rounded shape clips them at its edges.
    func edgeToEdgeInCard() -> some View {
        contentMargins(.horizontal, AnalyzeTrinketBand.cardPadding, for: .scrollContent)
            .scrollClipDisabled()
            .padding(.horizontal, -AnalyzeTrinketBand.cardPadding)
    }
}
