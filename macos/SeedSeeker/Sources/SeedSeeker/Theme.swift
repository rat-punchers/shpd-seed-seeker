// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit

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
                .background(Color.seedAccent.opacity(configuration.isPressed ? 0.18 : hovered && enabled ? 0.09 : 0),
                            in: RoundedRectangle(cornerRadius: radius))
                .opacity(enabled ? 1 : 0.45)
                .onHover { hovered = $0 }
        }
    }
}
