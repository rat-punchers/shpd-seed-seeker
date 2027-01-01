// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

/// Three watchfires across a valley. Render to the same whole-pixel grid as Moonrise.
extension NightLandscape {
    func signalValley() {
        for y in 0..<height {
            let color = y < 61 ? mix(0x11163c, 0x395493, Double(y) / 61)
                : mix(0x395493, 0x85ecd4, Double(y - 61) / 36)
            rect(0, y, width, 1, color)
        }
        for x in 0..<width {
            let u = Double(x)
            let top = 17 + 11 * sin(u / 32) + 3 * sin(u / 9)
            let intensity = 0.48 + 0.2 * cos(u / 5) + 0.13 * sin(u / 2.5)
            for y in 0..<72 {
                let base = mix(0x11163c, 0x395493, Double(y) / 61)
                let a = max(0, 1 - abs((Double(y) - top) / 40))
                pixel(x, y, mix(base, 0x28cbbd, a * a * intensity))
            }
        }
        for _ in 0..<203 {
            pixel(random(width), random(65), [0x95b4fa, 0x9af6f4, 0xe1eee5][random(3)])
        }
        for (x, y) in [(291, 38), (356, 14), (461, 22), (405, 47), (248, 21)] {
            rect(x - 1, y, 3, 1, 0xddfaff)
            rect(x, y - 2, 1, 5, 0xddfaff)
            light(x, y, radius: 6, tint: 0x38e5fe, power: 0.47)
        }
        light(416, 29, radius: 32, tint: 0x8de4ff, power: 0.5)
        for j in -10...10 {
            let dx = Int(sqrt(110 - Double(j * j)))
            let end = abs(j + 3) < 10 ? 5 - Int(sqrt(110 - Double((j + 3) * (j + 3)))) : dx
            rect(416 - dx, 29 + j, min(dx, end) + dx + 1, 1, 0xd7ffff)
        }
        for (offset, base, shade, edge) in [(0, 70, 0x4868a4, 0x88c8c7), (71, 81, 0x313b78, 0x547cad),
                                            (24, 93, 0x242752, 0x3a4e83), (55, 112, 0x141a3e, 0x333360)] {
            var noise = 0
            for x in 0..<width {
                noise = min(3, max(-3, noise + random(3) - 1))
                let u = Double(x + offset)
                let ground = base + Int(8 * sin(u / 21) + 6 * sin(u / 9)) + noise
                rect(x, ground, 1, 128 - ground, shade)
                rect(x, ground, 1, random(5) + 1, edge)
                if base > 80 && random(4) == 0 { pine(x, ground + 3, random(14) + 6, shade) }
            }
        }
        for (left, y, right, end) in [(298, 60, 369, 36), (369, 36, 451, 55)] {
            for x in stride(from: left, through: right, by: 4) {
                let t = Double(x - left) / Double(right - left)
                let dy = Double(end - y) * t - 11 * sin(Double.pi * t)
                pixel(x, y + Int(dy), 0xffe790)
            }
        }
        watchtower(298, 60, 5)
        watchtower(451, 55, 6)
        watchtower(369, 36, 10)
        for x in 261..<width {
            let ground = 123 - max(0, abs(x - 373) - 37) / 2 + random(3)
            rect(x, ground, 1, height - ground, 0x0d1126)
            if random(4) == 0 { pine(x, ground + 5, 15 + random(22), 0x0d1126) }
        }
    }

    private func watchtower(_ x: Int, _ y: Int, _ r: Int) {
        let stone = 0x151631, lit = 0x513557
        for i in -r * 4...r * 4 {
            let top = y + 6 * r + abs(i) / 3 + random(3)
            rect(x + i, top, 1, 128 - top, stone)
            if random(3) == 0 { rect(x + i, top, 1, random(12) + 1, 0x29244e) }
        }
        rect(x - r, y + r, 2 * r + 1, r * 6, stone)
        rect(x - r, y + r, r / 2, r * 5, lit)
        rect(x - r - 2, y + r, 2 * r + 5, 4, stone)
        for i in stride(from: -r - 2, through: r, by: 4) {
            rect(x + i, y + r - 2, 2, 2, stone)
            rect(x + i, y + r - 2, 2, 1, 0xff9850)
        }
        for j in 2...4 {
            rect(x - 2, y + r * j, 3, 4, 0xffc366)
            light(x, y + r * j, radius: 7, tint: 0xff7524, power: 0.6)
        }
        light(x, y, radius: r * 4, tint: 0xfd8043, power: 0.88)
        for i in -r + 2...r - 2 {
            let h = max(1, r * 2 - abs(i) * 2 + random(r))
            rect(x + i, y + r - h, 1, h, 0xff9950)
            rect(x + i, y + r - h / 2, 1, h / 2, 0xffed83)
        }
        for _ in 0..<14 { pixel(x - r + random(r * 2), y - random(2 * r + 5), 0xffec9a) }
        light(x, y, radius: r + 2, tint: 0xfffbd2)
    }
}

struct NetworkBanner: View {
    private static let skyline = NightLandscape().image(beacons: true)
    let title: String
    let subtitle: String

    var body: some View {
        GeometryReader { box in
            let width = box.size.width
            let compact = width < 565
            let art = box.size.height * 4
            ZStack(alignment: .leading) {
                Color(rgb: 0x141630)
                Image(decorative: Self.skyline, scale: 1)
                    .resizable().interpolation(.none)
                    .frame(width: art, height: art / 4)
                    .frame(width: width, alignment: .trailing)
                    .offset(x: max(0, art - width) * 0.36)
                LinearGradient(stops: [
                    .init(color: Color(rgb: 0x141630), location: 0),
                    .init(color: Color(rgb: 0x141630), location: min(0.42, max(0, 1 - art / width))),
                    .init(color: Color(rgb: 0x141630).opacity(0.85), location: compact ? 0.52 : 0.45),
                    .init(color: .clear, location: compact ? 0.89 : 0.69),
                ], startPoint: .leading, endPoint: .trailing)
                VStack(alignment: .leading, spacing: 7) {
                    Text(title).font(.system(size: compact ? 24 : 32, weight: .bold, design: .serif))
                    Text(subtitle).font(.body).foregroundStyle(Color(rgb: 0xd0d4ec))
                        .fixedSize(horizontal: false, vertical: true)
                }
                .foregroundStyle(.white)
                .frame(width: min(412, width * (compact ? 0.63 : 0.49)), alignment: .leading)
                .padding(.leading, compact ? 18 : 27)
            }
            .frame(width: width, height: box.size.height).clipped()
        }
        .frame(height: 149)
        .clipShape(RoundedRectangle(cornerRadius: 15))
    }
}
#endif
