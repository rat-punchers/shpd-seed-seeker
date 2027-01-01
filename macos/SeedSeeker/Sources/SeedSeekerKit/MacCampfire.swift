// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

/// A second location in the scout’s journey. The right bank stays in view at
/// any aspect ratio, leaving the cool, quiet end of the lake for status text.
struct Campfire: View {
    private static let image = NightLandscape().campsite()

    var body: some View {
        GeometryReader { proxy in
            let w = proxy.size.width, h = proxy.size.height
            let artWidth = min(w * 1.68, max(w, h * 4))
            ZStack(alignment: .trailing) {
                Color(rgb: 0x16152d)
                Image(decorative: Self.image, scale: 1)
                    .resizable().interpolation(.none)
                    .frame(width: artWidth, height: max(h, artWidth / 4))
                    .offset(x: (artWidth - w) * 0.17, y: min(0, h - artWidth / 4) * 0.34)
                LinearGradient(stops: [
                    .init(color: Color(rgb: 0x111129).opacity(0.96), location: 0),
                    .init(color: Color(rgb: 0x14132d).opacity(0.83), location: 0.28),
                    .init(color: Color(rgb: 0x171331).opacity(0.26), location: 0.53),
                    .init(color: .clear, location: 0.7)
                ], startPoint: .leading, endPoint: .trailing)
                .frame(width: w)
            }
            .frame(width: w, height: h, alignment: .trailing).clipped()
        }
        .accessibilityHidden(true).allowsHitTesting(false)
    }
}

extension NightLandscape {
    func campsite() -> CGImage {
        for y in 0..<84 {
            let color = y < 44 ? mix(0x101335, 0x5d4187, Double(y) / 44)
                : mix(0x5d4187, 0xef888e, Double(y - 44) / 33)
            rect(0, y, width, 1, color)
        }
        light(327, 71, radius: 98, tint: 0xffb665, power: 0.85)
        for _ in 0..<237 {
            let x = random(width), y = random(56)
            pixel(x, y, [0x8f7fbf, 0xb79ac4, 0xe0c4f2, 0xffdabc][random(4)])
        }
        for (x, y) in [(249, 29), (342, 13), (401, 31), (299, 10), (380, 17), (193, 46), (448, 8)] {
            rect(x - 1, y, 3, 1, 0xf5cbce)
            rect(x, y - 2, 1, 5, 0xf5cbce)
            light(x, y, radius: 6, tint: 0xffdab4, power: 0.9)
        }
        for i in 0..<38 {
            let ink = mix(0xffefaa, 0x5c4187, Double(i) / 38)
            pixel(352 + i, 39 - i / 2, ink)
            if i < 7 { pixel(353 + i, 39 - i / 2, ink) }
        }
        light(352, 39, radius: 8, tint: 0xffce86)
        for (x, y, span) in [(277, 45, 38), (343, 52, 40), (385, 41, 36), (244, 54, 22), (428, 49, 30)] {
            for i in 0..<span {
                let h = min(i / 3, (span - i) / 3, 3 + Int(2.5 * sin(Double(i) / 4)) + random(2))
                rect(x + i, y - h, 1, h, 0x7b538b)
            }
            rect(x - 4, y, span + 9, 1, 0xf7a58d)
            rect(x + 7, y + 2, span / 2, 1, 0xc97a98)
        }
        for (offset, base, shade, edge) in [(0, 65, 0x88558a, 0xe5959c), (45, 71, 0x4b3a6c, 0xa86095),
                                            (19, 80, 0x28264e, 0x594277)] {
            var noise = 0
            for x in 0..<width {
                let u = Double(x + offset)
                let y = base + Int(sin(u / 20) * 9 + sin(u / 7) * 4) + noise
                noise = min(4, max(-4, noise + random(3) - 1))
                rect(x, y, 1, 85 - y, shade)
                rect(x, y, 1, random(4), edge)
                if base == 80 && random(3) == 0 { pine(x, y + 3, 6 + random(13), shade) }
            }
        }
        for y in 84..<128 {
            let base = mix(0xb876a2, 0x1e2141, Double(y - 84) / 19)
            rect(0, y, width, 1, base)
            for _ in 0..<44 {
                let x = random(width)
                rect(x, y, random(13) + 1, 1, abs(x - 336) < 27 ? 0xffb389 : mix(base, 0x544679, 0.7))
            }
        }
        for x in 200..<width {
            let d = abs(x - 345)
            let ground = 112 - d / 4 + random(3)
            rect(x, ground, 1, height - ground, 0x18182e)
            if d > 73 && random(4) == 0 { pine(x, ground + 4, 27 + random(32), 0x161530) }
        }
        for x in [191, 248, 271, 455, 473, 491, 505] { pine(x, 114, 65 + random(48), 0x0c1024) }
        for x in 283...491 {
            let edge = 110 - min(abs(388 - x) / 7, 6) + random(3)
            rect(x, edge, 1, 128 - edge, 0x0e1022)
            if random(4) == 0 { rect(x, edge, 1, 4, 0x37304c) }
        }
        for _ in 0..<195 {
            let x = random(134) + 316, y = random(18) + 107
            rect(x, y, random(4) + 1, 1, abs(x - 377) < 32 ? 0x60334a : 0x2c233e)
        }
        // A pitched tent with a lit flap.
        for j in 0..<31 {
            let half = j * 2 / 3
            rect(413 - half, 75 + j, half * 2 + 1, 1, 0xe48345)
            rect(414 + half, 75 + j, 24, 1, 0x73344b)
            rect(413 - half, 75 + j, 2, 1, 0xffcb66)
            rect(413 - j / 3, 75 + j, j / 2, 1, 0x271e32)
            rect(416 + half, 75 + j, 1, 1, 0xd45c43)
        }
        for i in 0..<26 { rect(412 + i, 73, 1, 2, 0xffad64) }
        rect(412, 70, 2, 5, 0x6e4052)
        rect(435, 70, 2, 5, 0x472940)
        for x in [394, 434] { rect(x, 102, 2, 5, 0x1b122c) }
        for (x, y) in [(404, 99), (431, 88)] {
            rect(x - 1, y - 2, 5, 8, 0x431d26)
            rect(x, y, 3, 4, 0xffd460)
            light(x + 1, y, radius: 11, tint: 0xff901b, power: 0.74)
        }
        campFire()
        return bitmap()
    }

    private func campFire() {
        // A traveller resting on a fallen log.
        rect(328, 100, 32, 8, 0x311d31)
        rect(329, 100, 31, 2, 0x804451)
        rect(354, 102, 5, 4, 0xb46442)
        let sprite = [
            "      rrrrr     ", "    rrrrrrrry   ", "    rdrddrrryy  ", "   rdrrbbbbbb   ",
            "   rrrbbbbbbb   ", "  rrrrbbbybby   ", "  ddrrbbbbbbb   ", "    rrdrrrro    ",
            "    drddrrrry   ", "  drrrdddbdby   ", "  rddrd bbbby   ", " drrrdd bbbbyoo ",
            "  rdddd bbbbbbb ", " rrddd  bbbbbyb ", "rdrrdd bbbbb by ", "rdddrr bbbbb bby",
        ]
        let palette: [Character: Int] = ["r": 0xd8403d, "d": 0x6b2743, "b": 0x15152d, "y": 0xffdd83, "o": 0xfa762b]
        for (j, row) in sprite.enumerated() {
            for (i, c) in row.enumerated() {
                if let color = palette[c] { rect(333 + i * 2, 72 + j * 2, 2, 2, color) }
            }
        }
        light(379, 99, radius: 43, tint: 0xfe5720, power: 0.73)
        for j in 0..<12 {
            rect(367 + j * 2, 106 + j / 3, 2, 4, 0x42243a)
            rect(369 + j * 2, 111 - j / 2, 2, 3, 0x672938)
        }
        for i in -10...10 {
            let h = 19 - abs(i) * 2 + random(6) + (i == -3 ? 5 : 0)
            guard h > 0 else { continue }
            rect(379 + i, 108 - h, 1, h, 0xff581c)
            rect(379 + i, 108 - h * 2 / 3, 1, h * 2 / 3, 0xffbc38)
            rect(379 + i, 108 - h / 3, 1, h / 3, 0xfff29a)
        }
        light(379, 99, radius: 18, tint: 0xffc12b, power: 0.53)
        for _ in 0..<37 {
            let x = 363 + random(32), y = 55 + random(39)
            pixel(x, y, 0xffca4d)
            light(x, y, radius: 3, tint: 0xff8337, power: 0.68)
        }
    }
}
#endif
