// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

extension Color {
    init(rgb: Int) {
        self.init(.sRGB, red: Double(rgb >> 16 & 255) / 255,
                  green: Double(rgb >> 8 & 255) / 255, blue: Double(rgb & 255) / 255)
    }

    /// Keep semantic game colours readable on both inspector surfaces.
    private static func adaptive(_ light: Int, _ dark: Int) -> Color {
        Color(nsColor: NSColor(name: nil) { appearance in
            let rgb = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light
            return NSColor(srgbRed: CGFloat(rgb >> 16 & 255) / 255,
                           green: CGFloat(rgb >> 8 & 255) / 255, blue: CGFloat(rgb & 255) / 255, alpha: 1)
        })
    }

    static let workspace = adaptive(0xfcfcfe, 0x1b1b21)
    static let inspector = adaptive(0xf1f1f6, 0x23232d)
    static let panel = adaptive(0xffffff, 0x30303b)
    static let hairline = adaptive(0xdedee8, 0x41414d)
    static let iris = adaptive(0x634acf, 0xb6a3ff)
    static let action = adaptive(0x6950d5, 0x7556db)
    static let shatteredGreen = adaptive(0x197339, 0x83fc64)
    static let shatteredMint = adaptive(0x08734f, 0x78dba9)
    static let shatteredYellow = adaptive(0x875006, 0xffd580)
    static let resinDonor = adaptive(0x7643ad, 0xc9a6f5)
    static let resinDonorTint = Color(rgb: 0x8c64dc)
}

extension View {
    func insetPanel(radius: CGFloat = 12) -> some View {
        background(Color.panel, in: RoundedRectangle(cornerRadius: radius))
            .overlay(RoundedRectangle(cornerRadius: radius).strokeBorder(Color.hairline, lineWidth: 0.8))
    }
}

/// Plain native buttons with a visible rollover on a dense surface.
struct Rollover: ButtonStyle {
    var radius: CGFloat = 8
    func makeBody(configuration: Configuration) -> some View {
        Face(configuration: configuration, radius: radius)
    }

    private struct Face: View {
        let configuration: ButtonStyleConfiguration
        let radius: CGFloat
        @State private var hovered = false
        @Environment(\.isEnabled) private var enabled
        var body: some View {
            configuration.label
                .contentShape(Rectangle())
                .background(Color.iris.opacity(configuration.isPressed ? 0.18 : hovered && enabled ? 0.09 : 0),
                            in: RoundedRectangle(cornerRadius: radius))
                .opacity(enabled ? 1 : 0.45)
                .onHover { hovered = $0 }
        }
    }
}
