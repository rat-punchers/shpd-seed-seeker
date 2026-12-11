// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

/// Item-slot numbers drawn with the game's 3×5 `pixel_font.png` glyphs, the way
/// `ItemSlot` shows a quantity or `+N` level: a coloured core inside the font's
/// own 1px black outline, no background, and one column of negative tracking.
struct AnalyzePixelText: View {
    /// `ItemSlot.UPGRADED`.
    static let upgraded = Color(red: 0x44 / 255, green: 0xFF / 255, blue: 0x44 / 255)
    /// `ItemSlot.DEGRADED`.
    static let degraded = Color(red: 0xFF / 255, green: 0x44 / 255, blue: 0x44 / 255)

    let text: String
    var color: Color = .white
    /// Points per font pixel.
    var scale: CGFloat = 2

    private var glyphs: [[String]] {
        text.compactMap { Self.glyphs[$0 == "–" ? "-" : $0] }
    }

    private var size: CGSize {
        let widths = glyphs.map { $0[0].count }
        let units = widths.reduce(0, +) - max(0, widths.count - 1)
        return CGSize(width: CGFloat(max(0, units)) * scale, height: Self.height * scale)
    }

    var body: some View {
        Canvas { context, _ in
            for (mark, shading) in [(Character("o"), Color.black), (Character("#"), color)] {
                var path = Path()
                var originX = 0
                for glyph in glyphs {
                    for (row, line) in glyph.prefix(Int(Self.height)).enumerated() {
                        for (column, pixel) in line.enumerated() where pixel == mark {
                            path.addRect(CGRect(
                                x: CGFloat(originX + column) * scale,
                                y: CGFloat(row) * scale,
                                width: scale,
                                height: scale
                            ))
                        }
                    }
                    originX += glyph[0].count - 1
                }
                context.fill(path, with: .color(shading))
            }
        }
        .frame(width: size.width, height: size.height)
        .accessibilityHidden(true)
    }

    /// Ink rows of each glyph; the font's eighth row is always blank.
    private static let height: CGFloat = 7

    /// `.` transparent, `o` outline, `#` core. Extracted from the game's
    /// `assets/fonts/pixel_font.png`.
    private static let glyphs: [Character: [String]] = [
        "+": [".....", ".ooo.", "oo#oo", "o###o", "oo#oo", ".ooo.", "....."],
        "-": [".....", ".....", "ooooo", "o###o", "ooooo", ".....", "....."],
        "0": ["ooooo", "oo##o", "o#o#o", "o#o#o", "o#o#o", "o##oo", "ooooo"],
        "1": [".ooo", "oo#o", "o##o", "oo#o", ".o#o", ".o#o", ".ooo"],
        "2": ["ooooo", "o##oo", "ooo#o", "oo#oo", "o#ooo", "o###o", "ooooo"],
        "3": ["ooooo", "o##oo", "ooo#o", ".o#oo", "ooo#o", "o##oo", "ooooo"],
        "4": ["ooooo", "o#o#o", "o#o#o", "o###o", "ooo#o", "..o#o", "..ooo"],
        "5": ["ooooo", "o###o", "o#ooo", "o##oo", "ooo#o", "o##oo", "ooooo"],
        "6": ["ooooo", "oo##o", "o#ooo", "o###o", "o#o#o", "o###o", "ooooo"],
        "7": ["ooooo", "o###o", "ooo#o", "oo#oo", "o#oo.", "o#o..", "ooo.."],
        "8": ["ooooo", "o###o", "o#o#o", "oo#oo", "o#o#o", "o###o", "ooooo"],
        "9": ["ooooo", "o###o", "o#o#o", "o###o", "ooo#o", "o##oo", "ooooo"],
    ]
}
