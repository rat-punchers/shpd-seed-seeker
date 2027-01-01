// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import Foundation

extension NightLandscape {
    func citadel() {
        let stone = 0x292548, detail = 0x423466
        for x in 312..<438 {
            let arch = abs((x - 312) % 17 - 8)
            let h = arch > 6 ? 21 : 3 + 10 - Int(sqrt(49 - Double(arch * arch)) * 1.5)
            rect(x, 79, 1, h, detail)
            if arch == 7 { rect(x, 80, 1, h, 0xc67275) }
            if x % 17 == 0 { rect(x, 77, 1, 2, stone) }
        }
        rect(313, 79, 117, 1, 0xf59379)
        for (x, y, span) in [(401, 51, 7), (423, 36, 9), (441, 49, 6), (451, 44, 8)] {
            tower(x, y, span, detail, 0x74507b)
        }
        rect(402, 55, 50, 33, detail)
        for x in stride(from: 402, to: 452, by: 4) { rect(x, 53, 2, 2, detail) }
        tower(411, 41, 11, stone, 0x71486a)
        tower(430, 29, 13, stone, 0x734f75)
        tower(440, 54, 9, stone, 0x704567)
        rect(430, 5, 1, 11, stone)
        for i in 1...12 {
            rect(430 + i, 5 + Int(sin(Double(i) / 3.2)), 1, 4 - i / 4, 0xd24455)
        }
        rect(410, 59, 33, 24, stone)
        for x in stride(from: 410, to: 443, by: 4) { rect(x, 57, 2, 2, stone) }
        for x in stride(from: 413, to: 443, by: 6) {
            rect(x, 63, 1, 3, 0xffbc6c)
            light(x, 64, radius: 4, tint: 0xff7b32, power: 0.4)
        }
        tower(395, 66, 7, stone, 0x664469)
        tower(404, 62, 9, stone, 0x784c6c)
        rect(397, 70, 7, 10, stone)
        rect(398, 74, 3, 6, 0xffb463)
        light(399, 77, radius: 8, tint: 0xff8a32, power: 0.65)
        for x in 383..<width {
            let top = 85 - min(13, (x - 383) / 4) + random(3)
            rect(x, top, 1, 100 - top, stone)
            if random(3) == 0 { rect(x, top, 1, random(12), detail) }
            if x > 448 && random(4) == 0 { pine(x, top + 6, 10 + random(21), stone) }
        }
        for x in 371..<389 {
            if (x - 371) % 6 == 0 { pixel(x, 78, 0xffc769) }
        }
    }

    private func tower(_ x: Int, _ y: Int, _ span: Int, _ dark: Int, _ edge: Int) {
        let left = x - span / 2
        rect(left, y, span, 79 - y, dark)
        rect(left, y + 2, span / 3, 77 - y, edge)
        rect(left, y + 1, 1, 78 - y, 0xc37a7d)
        for i in 0...span + 2 {
            let size = max(0, Int(pow(Double(i) / Double(span + 2), 1.7) * Double(span) / 2))
            rect(x - size, y - span - 2 + i, 2 * size + 1, 1, dark)
            pixel(x - size, y - span - 2 + i, edge)
        }
        rect(left - 1, y + 1, span + 2, 1, dark)
        for j in stride(from: y + 4, to: 75, by: 7) {
            for i in stride(from: left + 2, to: left + span - 1, by: 4) {
                rect(i, j, 1, 3, random(4) == 0 ? dark : 0xffc278)
                if random(3) == 1 { light(i, j + 1, radius: 4, tint: 0xff8532, power: 0.55) }
            }
        }
    }

    func pine(_ x: Int, _ y: Int, _ h: Int, _ ink: Int) {
        rect(x, y - h, 1, h, ink)
        for j in 3..<(h * 9 / 10) {
            let branch = (j / 4) * (j % 5 + 4) / 10
            for sign in [-1, 1] {
                for i in 0...branch {
                    rect(x + sign * i, y - h + j + i / 2, 1, 1 + random(3), ink)
                }
            }
        }
    }

    func shore() {
        for side in [-1, 1] {
            let near = side < 0 ? 339 : 409
            for d in 0..<min(near, width - near) + 55 {
                let x = near + side * d
                let ground = 101 - d / 5 + random(4)
                rect(x, ground, 1, 6 + d / 5, 0x26234b)
                if random(5) == 0 { pine(x, ground + 3, 7 + random(16) + d / 8, 0x26234b) }
            }
        }
        for x in 0..<width {
            let distance = abs(x - 373)
            let ground = Int(130 - Double(distance) * 0.22 + 4 * sin(Double(x) / 12)) + random(3)
            rect(x, ground, 1, 128, 0x111328)
            if distance > 73 && random(4) == 0 {
                pine(x, ground + 4, 19 + random(35), 0x14152e)
            }
        }
        for x in [190, 230, 252, 478, 505] {
            pine(x, 122, 76 + random(33), 0x0d1025)
        }
        // A mossy outcrop, a little traveller and a lamp.
        for x in 243...340 {
            let y = 100 + (x > 332 ? 1 : 0) + random(2)
            rect(x, y, 1, 28, 0x101127)
            rect(x, y, 1, 2, 0x61425c)
            if random(3) == 0 { rect(x, y - random(4), 1, 3, 0x101127) }
            if random(5) == 0 { rect(x, y + 3, 1, random(11), 0x292342) }
        }
        let figure = [
            "       rrrr       ", "      rrrrry      ", "     brrrbbby     ",
            "     brrbbbb      ", "      bbrbby      ", "      rrrrrr  d   ",
            "     rrrbbdd  d   ", "   rrrrbbbdyyyd   ", " rrrrbrbbbb   d   ",
            "rrr rbrbbby   d   ", "  r brrbbbby  d   ", "   rrrbbbbby  d   ",
            "  rrrbbbbbbb  d   ", "     bb  bb   d   ", "    bbb  bby  d   ",
        ]
        let palette: [Character: Int] = ["r": 0xe34245, "b": 0x161426, "y": 0xffaf5c, "d": 0x703747]
        for (j, row) in figure.enumerated() {
            for (i, c) in row.enumerated() {
                if let color = palette[c] { pixel(309 + i, 86 + j, color) }
            }
        }
        rect(323, 90, 4, 1, 0x402449)
        rect(325, 91, 1, 3, 0x392339)
        rect(324, 94, 3, 3, 0xffcb53)
        light(325, 95, radius: 13, tint: 0xff7222, power: 0.75)
        rect(325, 94, 1, 3, 0xffffbc)
        for _ in 0..<32 {
            let x = 230 + random(90), y = 68 + random(53)
            pixel(x, y, 0xffb572)
            light(x, y, radius: 3, tint: 0xff922b, power: 0.35)
        }
    }
}
#endif
