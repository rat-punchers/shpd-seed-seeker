// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI
import UIKit

extension AppTheme {
    /// Every glass morph shares one spring, so shapes that split, merge and
    /// grow in the same gesture move as a single material.
    static func glassSpring(_ reduceMotion: Bool) -> Animation? {
        reduceMotion ? nil : .spring(response: 0.42, dampingFraction: 0.8)
    }

    static func glowDisplayColor(_ glow: ItemGlow) -> Color {
        glow == curseGlow ? curse : accent
    }
}

extension View {
    /// Every choice keeps its own glass, so a GlassEffectContainer can melt
    /// choices into one another as rows change. The selection is a tinted lens
    /// inside that glass which glides to the new choice rather than re-tinting
    /// in place.
    func glassChoice<Value: Hashable & Sendable, S: Shape>(
        _ value: Value, selected: Bool, lens: String = "lens", in namespace: Namespace.ID,
        tint: Color = AppTheme.accent, shape: S
    ) -> some View {
        background {
            if selected {
                shape.fill(tint.opacity(0.12))
                    .overlay { shape.stroke(tint.opacity(0.48), lineWidth: 0.5) }
                    .matchedGeometryEffect(id: lens, in: namespace)
            }
        }
        .navigationGlass(.regular.interactive(), in: shape)
        .glassEffectID(value, in: namespace)
    }

    func glassChoice<Value: Hashable & Sendable>(
        _ value: Value, selected: Bool, lens: String = "lens", in namespace: Namespace.ID,
        tint: Color = AppTheme.accent
    ) -> some View {
        glassChoice(value, selected: selected, lens: lens, in: namespace, tint: tint, shape: .capsule)
    }
}

/// Copy confirms in place: the glass takes on the accent and the symbol
/// morphs into a checkmark, then settles back.
struct GlassCopyButton: View {
    let text: String
    let label: String
    var size: CGFloat = 40
    var inline = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var copied = false
    @State private var reset: Task<Void, Never>?

    var body: some View {
        Button {
            UIPasteboard.general.string = text
            withAnimation(AppTheme.glassSpring(reduceMotion)) { copied = true }
            reset?.cancel()
            reset = Task { @MainActor in
                try? await Task.sleep(for: .seconds(1.4))
                guard !Task.isCancelled else { return }
                withAnimation(AppTheme.glassSpring(reduceMotion)) { copied = false }
            }
        } label: {
            Image(systemName: copied ? "checkmark" : "doc.on.doc")
                .font(.system(size: size * 0.4, weight: .semibold))
                .foregroundStyle(copied || inline ? AppTheme.accent : Color.primary.opacity(0.8))
                .contentTransition(.symbolEffect(.replace))
                .frame(width: size, height: size)
                .background {
                    if !inline {
                        Color.clear.navigationGlass(.regular.interactive(), in: .circle)
                    }
                }
        }
        .buttonStyle(.plain)
        .sensoryFeedback(.success, trigger: copied) { _, now in now }
        .accessibilityLabel(label)
        .accessibilityValue(copied ? "Copied" : "")
        .onDisappear { reset?.cancel() }
    }
}

/// The four starting trinkets share one lens: applying another slides the
/// lens across rather than moving a border.
struct TrinketGlassShortcuts: View {
    let world: ScoutWorld
    let enabled: Bool
    var size: CGFloat = 38
    let onSelect: (String) -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Namespace private var lens

    var body: some View {
        GlassEffectContainer(spacing: 6) {
            HStack(spacing: 6) {
                ForEach(Array(world.trinketOrder.prefix(4))) { item in
                    let applied = world.selectedTrinket == item.id
                    Button { onSelect(applied ? "none" : item.id) } label: {
                        ItemSpriteView(item: item, pointSize: Int(size * 0.58))
                            .scaleEffect(applied && !reduceMotion ? 1.12 : 1)
                            .frame(width: size, height: size)
                            .glassChoice(item.id, selected: applied, in: lens,
                                         shape: .rect(cornerRadius: size * 0.32))
                    }
                    .buttonStyle(.plain)
                    .disabled(!enabled)
                    .opacity(enabled ? 1 : 0.55)
                    .accessibilityLabel(item.name)
                    .accessibilityValue(applied ? "Applied +3" : "Not applied")
                    .accessibilityAddTraits(applied ? [.isSelected] : [])
                }
            }
        }
        .animation(AppTheme.glassSpring(reduceMotion), value: world.selectedTrinket)
        .sensoryFeedback(.selection, trigger: world.selectedTrinket)
    }
}
