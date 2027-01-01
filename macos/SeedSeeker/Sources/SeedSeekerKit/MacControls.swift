// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

package extension EnvironmentValues {
    @Entry var seedGlassEnabled = true
}

package extension View {
    func navigationGroup() -> some View { modifier(NavigationGroup()) }
    func navigationButton() -> some View { modifier(NavigationButton()) }
    func primaryActionStyle(destructive: Bool = false) -> some View {
        modifier(PrimaryAction(destructive: destructive))
    }
}

private struct NavigationGroup: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) private var opaque
    @Environment(\.seedGlassEnabled) private var allowGlass

    func body(content: Content) -> some View {
        let controls = content.padding(.horizontal, 9).padding(.vertical, 4)
        if #available(macOS 26.0, *), !opaque, allowGlass {
            GlassEffectContainer(spacing: 5) {
                controls.glassEffect(.regular, in: .capsule)
            }
        } else {
            controls.background(Color.panel, in: Capsule())
                .overlay(Capsule().strokeBorder(Color.hairline))
        }
    }
}

private struct NavigationButton: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) private var opaque
    @Environment(\.seedGlassEnabled) private var allowGlass

    func body(content: Content) -> some View {
        if #available(macOS 26.0, *), !opaque, allowGlass {
            content.buttonStyle(.glass)
        } else {
            content.buttonStyle(.bordered)
        }
    }
}

private struct PrimaryAction: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) private var opaque
    @Environment(\.seedGlassEnabled) private var allowGlass
    let destructive: Bool

    func body(content: Content) -> some View {
        if destructive {
            content.buttonStyle(.borderedProminent).tint(.red)
        } else if #available(macOS 26.0, *), !opaque, allowGlass {
            content.buttonStyle(.glassProminent).tint(Color.seedAccent).foregroundStyle(Color.onAccent)
        } else {
            content.buttonStyle(.borderedProminent).tint(Color.seedAccent).foregroundStyle(Color.onAccent)
        }
    }
}
#endif
