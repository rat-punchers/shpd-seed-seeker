import SeedSeekerKit
import SwiftUI

/// One chip: the item's sprite, its short name, the qualifiers that fit in a
/// capsule, and its stack badges — a cluster member's own included.
struct ChipView: View {
    let board: RequirementBoard
    /// The chip as this pass of the board drew it, with its own stack.
    let chip: BoardChip
    @Binding var dragging: RequirementChipDrag?
    let onOpen: (Int64) -> Void
    let perform: ([BoardEdit]) -> BoardRefusal?
    let onDrop: ([String], [Int64]) -> Bool
    @State private var isTargeted = false
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 5) {
            faceView(chip.face)
                .contentShape(Rectangle())
                .onTapGesture { onOpen(chip.key) }
            if badges.count != nil || badges.total != nil {
                StackBadgesView(chip: chip, badges: badges, perform: perform)
            }
        }
        .padding(.leading, 7).padding(.trailing, 7)
        .frame(height: 30)
        .background(Color(nsColor: .controlBackgroundColor), in: Capsule())
        .overlay(Capsule().strokeBorder(borderColour, lineWidth: focused ? 2 : 1))
        .opacity(dragging == .item(chip.key) ? 0.35 : 1)
        .contentShape(Capsule())
        .help(helpText)
        .focusable()
        .focused($focused)
        .onKeyPress(.return) { onOpen(chip.key); return .handled }
        .accessibilityAction { onOpen(chip.key) }
        .onKeyPress(.delete) { _ = perform([.remove(chip.key)]); return .handled }
        .onDrag {
            dragging = .item(chip.key)
            return NSItemProvider(object: NSString(string: "\(chip.key)"))
        } preview: {
            // A drag moves one item — for a chip with copies a bare copy of
            // it, the chip keeping its requirements — so what is lifted is
            // that item's face alone: no ×N, no Σ.
            faceView(chip.movingFace)
                .padding(.horizontal, 7)
                .frame(height: 30)
                .background(Color(nsColor: .controlBackgroundColor), in: Capsule())
                .overlay(Capsule().strokeBorder(Color.secondary.opacity(0.35), lineWidth: 1))
        }
        .dropDestination(for: String.self) { payload, _ in
            onDrop(payload, [chip.key])
        } isTargeted: { isTargeted = $0 }
        .contextMenu { menu }
        .accessibilityLabel(chip.description)
    }

    /// The badges beside the face: the chip's own, or — while one of its
    /// items is in flight — what its stack keeps, so the dimmed chip left
    /// behind already reads as the drop will leave it (a ×3 chip, ×2).
    private var badges: BoardBadges {
        chip.shownBadges(lifted: dragging == .item(chip.key))
    }

    /// A face without badges — sprite, name and qualifiers: the chip's own
    /// on the board, the item it lifts in a drag preview.
    private func faceView(_ face: ChipFace) -> some View {
        HStack(spacing: 5) {
            // No seed here: a chip names an item class the search is to
            // look for, so its ring keeps the catalog's own cell.
            if let catalogItem = face.catalogItem {
                ItemSpriteView(item: catalogItem,
                               glow: effectGlow(face.effect?.glowNames.first), pointSize: 16)
            } else if let kind = face.kind {
                WildcardSpriteView(kind: kind)
            }
            Text(face.name)
                .font(.system(size: 12, weight: .semibold))
                .lineLimit(1).truncationMode(.tail)
                .frame(maxWidth: 150, alignment: .leading)
            ForEach(face.tags, id: \.self) { tag in RequirementTagView(tag: tag) }
            effectBadge(face.effect, wildcard: face.catalogItem == nil)
            ForEach(face.trailingTags, id: \.self) { tag in RequirementTagView(tag: tag) }
            if face.uncursed {
                Text("✓")
                    .font(.system(size: 11, weight: .semibold, design: .monospaced))
                    .foregroundStyle(Color.shatteredMint)
                    .padding(.horizontal, 4)
                    .background(Color.shatteredMint.opacity(0.14), in: RoundedRectangle(cornerRadius: 4))
            }
        }
    }

    private var borderColour: Color {
        if isTargeted, case .item(let source)? = dragging, let dragged = board.chip(source),
           let colour = dropColour(dragged, onto: [chip.key]) { return colour }
        if chip.problem != nil { return .red }
        if focused { return .accentColor }
        return .secondary.opacity(0.35)
    }

    // MARK: The effect badge

    /// A single effect on a named item wants no badge of its own: the sprite
    /// is already pulsing that very colour — black, for a curse — and the
    /// tooltip names it. What is left for a badge is what one pulse cannot
    /// say: several effects at once, "any enchantment", which settles on no
    /// colour, and a wildcard's one effect, since its grayscale silhouette
    /// never pulses.
    @ViewBuilder private func effectBadge(_ effect: ChipEffect?, wildcard: Bool) -> some View {
        if let effect {
            if effect.anyEnchantment {
                Circle()
                    .fill(AngularGradient(colors: Self.spectrum, center: .center))
                    .frame(width: 11, height: 11)
            } else if effect.effects.count > 1 {
                Text("\(effect.effects.count)")
                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                    .padding(.horizontal, 4).frame(minWidth: 16, minHeight: 16)
                    .overlay(Capsule().strokeBorder(
                        AngularGradient(colors: effectColours(effect.effects), center: .center), lineWidth: 2.5))
            } else if wildcard, let glow = effectGlow(effect.effects.first) {
                let (red, green, blue) = glow.components
                let colour = Color(.sRGB, red: red, green: green, blue: blue)
                Circle()
                    .fill(colour)
                    .frame(width: 11, height: 11)
                    .shadow(color: colour, radius: 2.5)
            }
        }
    }

    /// Every effect's glow colour around the ring, the first closing it.
    private func effectColours(_ names: [String]) -> [Color] {
        let colours = names.map { name -> Color in
            let glow = effectGlow(name) ?? curseGlow
            let (red, green, blue) = glow.components
            return Color(.sRGB, red: red, green: green, blue: blue)
        }
        return colours + [colours[0]]
    }

    /// "Any enchantment" settles on no colour, so its dot holds them all.
    private static let spectrum: [Color] = [
        Color(red: 1, green: 1 / 3, blue: 1 / 3), Color(red: 1, green: 1, blue: 1 / 3),
        Color(red: 1 / 3, green: 1, blue: 1 / 3), Color(red: 1 / 3, green: 1, blue: 1),
        Color(red: 1 / 3, green: 1 / 3, blue: 1), Color(red: 1, green: 1 / 3, blue: 1),
        Color(red: 1, green: 1 / 3, blue: 1 / 3),
    ]

    // MARK: The tooltip

    /// What the web design shows in its hover card, as a native tooltip: the
    /// chip's title and details, then the relationships the badges only hint
    /// at, then what is wrong with it.
    private var helpText: String {
        var lines = [chip.title]
        if !chip.details.isEmpty { lines.append(chip.details.joined(separator: " · ")) }
        lines += chip.relations.map(relationLine)
        if let problem = chip.problem { lines.append(problem) }
        return lines.joined(separator: "\n")
    }

    // MARK: The context menu — the gestures as words

    @ViewBuilder private var menu: some View {
        Button("Edit…") { onOpen(chip.key) }
        let targets = joinTargets
        if !targets.isEmpty {
            Menu("Either/or with…") {
                ForEach(targets) { target in
                    Button(target.label) { _ = perform([.join(source: chip.key, target: target.id)]) }
                }
            }
        }
        // The chip's own stack, a cluster member's included.
        if chip.stack.canChangeCount {
            Divider()
            Menu("How many") {
                ForEach(chip.stack.countRange, id: \.self) { count in
                    Toggle("\(count)", isOn: Binding(
                        get: { chip.stack.count == count },
                        set: { on in if on { _ = perform([.setCount(chip.key, count)]) } }))
                }
            }
        }
        if chip.stack.canCountLevels {
            Button(chip.stack.total == nil ? "Count levels together" : "Stop counting levels") {
                _ = perform([.toggleLevels(chip.key)])
            }
        }
        if chip.canDetach {
            Divider()
            Button("On its own") { _ = perform([.detach(chip.key)]) }
        }
        Divider()
        Button("Remove", role: .destructive) { _ = perform([.remove(chip.key)]) }
    }

    /// The board entries this chip may join, under the names the core gives
    /// them; choosing one joins its first member the core offers.
    private var joinTargets: [ChipTarget] {
        board.items.compactMap { entry in
            guard let target = entry.members.first(where: { chip.join.contains($0) }) else { return nil }
            return ChipTarget(id: target, label: entry.name)
        }
    }
}

/// One entry of the "Either/or with…" menu.
struct ChipTarget: Identifiable {
    let id: Int64
    let label: String
}
