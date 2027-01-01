// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

package extension Color {
    private static func adaptive(_ light: Int, _ dark: Int) -> Color {
        Color(nsColor: NSColor(name: nil) { appearance in
            let rgb = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light
            return NSColor(srgbRed: CGFloat(rgb >> 16 & 255) / 255,
                           green: CGFloat(rgb >> 8 & 255) / 255, blue: CGFloat(rgb & 255) / 255, alpha: 1)
        })
    }

    static let workspace = Color(nsColor: .textBackgroundColor)
    static let inspector = Color(nsColor: .windowBackgroundColor)
    static let panel = Color(nsColor: .controlBackgroundColor)
    static let hairline = Color(nsColor: .separatorColor)
    static let seedAccent = adaptive(0x125331, 0x98eda2)
    static let onAccent = adaptive(0xf3ffed, 0x102918)
}

package extension View {
    func inspectorBackground() -> some View {
        background(Color.primary.opacity(0.035)).background(Color.inspector)
    }

    func insetPanel(radius: CGFloat = 6) -> some View {
        background(Color.panel, in: RoundedRectangle(cornerRadius: radius))
            .overlay(RoundedRectangle(cornerRadius: radius).strokeBorder(Color.hairline, lineWidth: 0.75))
    }
}
#endif
