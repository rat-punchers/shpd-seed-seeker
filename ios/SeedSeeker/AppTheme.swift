// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

enum AppTheme {
    static let background = Color("Night")
    static let surface = Color(red: 28/255, green: 31/255, blue: 50/255)
    static let raised = Color(red: 38/255, green: 42/255, blue: 65/255)
    static let accent = Color(red: 1, green: 191/255, blue: 116/255)
    static let upgrade = Color(red: 134/255, green: 240/255, blue: 177/255)
    static let softGreen = Color(red: 140/255, green: 217/255, blue: 170/255)
    static let seed = Color(red: 1, green: 218/255, blue: 158/255)
    static let teal = Color(red: 105/255, green: 220/255, blue: 206/255)
    static let lavender = Color(red: 185/255, green: 182/255, blue: 1)
}

/// Crop from the left to keep the moon, keep and reflection together on narrow screens.
struct KeepPanorama: View {
    var artwork = "Moonkeep"

    var body: some View {
        GeometryReader { proxy in
            let width = proxy.size.width
            let height = proxy.size.height
            Image(decorative: artwork)
                .resizable()
                .interpolation(.none)
                .frame(width: height * 3.6, height: height)
                .frame(width: min(width, height * 3.6), alignment: .trailing)
                .clipped()
                .overlay {
                    LinearGradient(stops: [
                        .init(color: AppTheme.background, location: 0),
                        .init(color: AppTheme.background.opacity(0.6), location: 0.36),
                        .init(color: .clear, location: 0.68)
                    ], startPoint: .leading, endPoint: .trailing)
                }
                .mask {
                    LinearGradient(stops: [.init(color: .clear, location: 0),
                                           .init(color: .black, location: 0.18)],
                                   startPoint: .leading, endPoint: .trailing)
                }
                .frame(width: width, alignment: .trailing)
        }
        .accessibilityHidden(true)
        .allowsHitTesting(false)
    }
}

struct KeepTitle: View {
    let title: String
    let subtitle: String
    var artwork = "Moonkeep"

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title)
                .font(.system(.largeTitle, design: .serif, weight: .bold))
                .foregroundStyle(.white)
                .accessibilityAddTraits(.isHeader)
            Text(subtitle)
                .font(.subheadline.weight(.medium))
                .foregroundStyle(AppTheme.seed)
        }
        .shadow(color: .black.opacity(0.7), radius: 4, y: 1)
        .padding(.leading, 22)
        .padding(.vertical, 20)
        .frame(maxWidth: .infinity, minHeight: 142, alignment: .leading)
        .background { KeepPanorama(artwork: artwork) }
    }
}
