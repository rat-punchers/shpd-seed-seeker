// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
import SwiftUI
import UIKit

/// The app and the iOS-only kit screens share one adaptive accent pair.
/// Resolve at display time so a window can change appearance in place.
public enum IOSDesign {
    public static let accent = adaptive(light: 0x125331, dark: 0x98EDA2)
    public static let onAccent = adaptive(light: 0xF3FFED, dark: 0x102918)
    public static let background = Color(uiColor: .systemGroupedBackground)
    public static let surface = Color(uiColor: .secondarySystemGroupedBackground)
    public static let raised = Color(uiColor: .tertiarySystemGroupedBackground)
    public static let separator = Color(uiColor: .separator)

    private static func adaptive(light: Int, dark: Int) -> Color {
        Color(uiColor: UIColor { traits in
            let rgb = traits.userInterfaceStyle == .dark ? dark : light
            return UIColor(red: CGFloat((rgb >> 16) & 255) / 255,
                           green: CGFloat((rgb >> 8) & 255) / 255,
                           blue: CGFloat(rgb & 255) / 255, alpha: 1)
        })
    }
}

public struct SeedActionStyle: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    public init() {}

    public func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.headline)
            .foregroundStyle(enabled ? IOSDesign.onAccent : Color.secondary)
            .multilineTextAlignment(.center)
            .padding(.horizontal, 18).padding(.vertical, 10)
            .frame(minHeight: 46)
            .background(enabled ? IOSDesign.accent : Color(uiColor: .tertiarySystemFill), in: .capsule)
            .overlay { if configuration.isPressed { Capsule().fill(Color.primary.opacity(0.1)) } }
            .contentShape(.capsule)
    }
}

public extension View {
    /// Floating navigation and actions use the system material. Preserve
    /// their boundaries over busy maps when Reduce Transparency is enabled.
    @ViewBuilder func navigationGlass<S: Shape>(_ glass: Glass, in shape: S) -> some View {
        modifier(NavigationGlass(glass: glass, shape: shape))
    }
}

private struct NavigationGlass<S: Shape>: ViewModifier {
    let glass: Glass
    let shape: S
    @Environment(\.accessibilityReduceTransparency) private var solid

    @ViewBuilder func body(content: Content) -> some View {
        if solid {
            content.background(IOSDesign.surface, in: shape)
                .overlay { shape.stroke(IOSDesign.separator, lineWidth: 0.5).allowsHitTesting(false) }
        } else {
            content.glassEffect(glass, in: shape)
        }
    }
}
#endif
