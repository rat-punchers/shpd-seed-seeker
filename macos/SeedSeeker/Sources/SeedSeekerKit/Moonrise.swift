// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

/// Original pixel landscape. Draw it once at logical resolution, independently
/// of screen scale. Anchor the skyline to the right edge as the window grows.
package struct Moonrise: View {
    package init() {}
    private static let art = NightLandscape().image()

    package var body: some View {
        GeometryReader { frame in
            let artWidth = frame.size.height * 4
            ZStack(alignment: .trailing) {
                Color(red: 0.072, green: 0.075, blue: 0.175)
                Image(decorative: Self.art, scale: 1)
                    .resizable().interpolation(.none)
                    .frame(width: artWidth, height: frame.size.height)
                    .offset(x: max(0, artWidth - frame.size.width) * 0.25)
                LinearGradient(stops: [
                    .init(color: Color(rgb: 0x13132e).opacity(0.96), location: 0),
                    .init(color: Color(rgb: 0x13132e).opacity(0.76), location: 0.27),
                    .init(color: Color(rgb: 0x13132e).opacity(0), location: 0.61),
                ], startPoint: .leading, endPoint: .trailing)
            }
            .frame(width: frame.size.width, height: frame.size.height, alignment: .trailing)
            .clipped()
        }
        .accessibilityHidden(true)
        .allowsHitTesting(false)
    }
}

/// Coordinates are in whole pixels, with (0, 0) at the top left.
final class NightLandscape {
    let width = 512, height = 128
    private var pixels = Array(repeating: UInt32(0), count: 512 * 128)
    private var state: UInt32 = 4919

    func image(beacons: Bool = false) -> CGImage {
        if beacons { signalValley() } else { sunset() }
        return bitmap()
    }

    private func sunset() {
        sky()
        peaks()
        citadel()
        water()
        shore()
    }

    func bitmap() -> CGImage {
        let data = pixels.withUnsafeBytes { Data($0) }
        let format = CGBitmapInfo.byteOrder32Big.rawValue | CGImageAlphaInfo.noneSkipLast.rawValue
        return CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                       bytesPerRow: width * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                       bitmapInfo: CGBitmapInfo(rawValue: format),
                       provider: CGDataProvider(data: data as CFData)!, decode: nil,
                       shouldInterpolate: false, intent: .defaultIntent)!
    }

    func random(_ n: Int) -> Int {
        state = 1664525 &* state &+ 1013904223
        return Int(state >> 8) % n
    }

    func mix(_ a: Int, _ b: Int, _ fraction: Double) -> Int {
        let t = min(1, max(0, fraction))
        func channel(_ shift: Int) -> Int {
            let first = (a >> shift) & 255, last = (b >> shift) & 255
            return (first + Int(Double(last - first) * t)) << shift
        }
        return channel(16) | channel(8) | channel(0)
    }

    func pixel(_ x: Int, _ y: Int, _ color: Int) {
        guard (0..<width).contains(x), (0..<height).contains(y) else { return }
        pixels[y * width + x] = (UInt32(color) << 8 | 255).bigEndian
    }

    func rect(_ x: Int, _ y: Int, _ w: Int, _ h: Int, _ color: Int) {
        for j in 0..<max(0, h) {
            for i in 0..<max(0, w) { pixel(x + i, y + j, color) }
        }
    }

    func light(_ x: Int, _ y: Int, radius: Int, tint: Int, power: Double = 1) {
        for j in max(0, y - radius)...min(height - 1, y + radius) {
            for i in max(0, x - radius)...min(width - 1, x + radius) {
                let t = 1 - hypot(Double(i - x), Double(j - y)) / Double(radius)
                guard t > 0 else { continue }
                let old = Int(UInt32(bigEndian: pixels[j * width + i]) >> 8)
                pixel(i, j, mix(old, tint, power * t * t))
            }
        }
    }

    private func sky() {
        for y in 0..<height {
            let color = y < 52 ? mix(0x141638, 0x765095, Double(y) / 52)
                : mix(0x765095, 0xff9874, Double(y - 52) / 36)
            rect(0, y, width, 1, color)
        }
        light(369, 70, radius: 143, tint: 0xffbf85, power: 0.93)
        for _ in 0..<155 {
            let x = random(width), y = random(61)
            pixel(x, y, [0xaca8d5, 0x9680be, 0xe0c1cf, 0xfff5c8][random(4)])
        }
        for (x, y) in [(271, 21), (314, 43), (399, 10), (471, 36), (200, 33), (94, 14)] {
            rect(x - 1, y, 3, 1, 0xf5b98b)
            rect(x, y - 2, 1, 5, 0xf5b98b)
            pixel(x, y, 0xffffed)
            light(x, y, radius: 7, tint: 0xffd698, power: 0.35)
        }
        light(362, 41, radius: 63, tint: 0xffba71, power: 1.3)
        for j in -18...18 {
            let dx = Int(sqrt(345 - Double(j * j)))
            rect(362 - dx, 41 + j, dx * 2 + 1, 1, mix(0xffffdb, 0xffdca2, Double(j + 12) / 30))
        }
        for (x, y, w) in [(279, 45, 59), (228, 27, 39), (339, 55, 49), (394, 42, 39),
                          (447, 25, 45), (445, 52, 69), (282, 63, 41), (355, 68, 77)] {
            let pale = y > 49
            for i in 0..<w {
                let dy = Int(2.1 + 1.8 * sin(Double(i) / 5) + sin(Double(i) / 3))
                let h = min(min(i, w - i) / 3, dy + random(2))
                rect(x + i, y - h, 1, h, pale ? 0xd98891 : 0x75548e)
            }
            rect(x - 4, y, w + 11, 1, pale ? 0xffb68c : 0xb67296)
            rect(x + w / 2, y + 2, w / 2 + 14, 1, pale ? 0xffbf8b : 0x91619c)
        }
        for (x, y) in [(329, 37), (337, 34), (332, 31), (388, 49)] {
            pixel(x - 1, y, 0x493054)
            pixel(x + 1, y, 0x493054)
            pixel(x, y + 1, 0x493054)
        }
    }

    private func peaks() {
        for (offset, base, dark, sunny) in [(0, 69, 0x81557e, 0xea9391), (42, 80, 0x503e74, 0xa5698f),
                                            (61, 89, 0x353265, 0x62477a)] {
            var noise = 0
            for x in 0..<width {
                let u = Double(x + offset)
                let wave = 7 * sin(u / 19) + 5 * sin(u / 8) + 2.4 * sin(u / 4.6)
                noise = min(4, max(-4, noise + random(3) - 1))
                let top = Int(Double(base) + wave) + noise + max(0, 12 - abs(x - 362) / 3)
                let lit = (cos(u / 8) + 0.6 * cos(u / 19)) * (x < 362 ? 1 : -1)
                for y in top..<max(top, 98) {
                    let sun = lit * 4 - Double(y - top + random(3)) * 0.59
                    let stone = mix(dark, sunny, min(sun, 0.72))
                    pixel(x, y, mix(stone, 0xea91a1, Double(y - top) / 65))
                }
            }
        }
    }

    private func water() {
        for y in 98..<height {
            let base = mix(0xce8195, 0x272652, Double(y - 98) / 21)
            rect(0, y, width, 1, base)
            for _ in 0..<52 {
                let x = 245 + random(242)
                let lit = abs(x - 362) < random(17) + 2
                let tint = lit ? 0xffdc91 : (random(2) == 1 ? 0x49365f : 0x996599)
                rect(x, y, 2 + random(9), 1, mix(base, tint, lit ? 0.9 : 0.45))
            }
        }
    }
}
#endif
