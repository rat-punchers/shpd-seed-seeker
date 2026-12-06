import CSeedFinder
import CoreGraphics
import Foundation
#if canImport(UIKit)
import UIKit
#endif

public struct RecognizedSeed: Identifiable, Sendable {
    public let code: String
    public let crop: Crop
#if canImport(UIKit)
    public var cropImage: UIImage?
#endif
    public var id: String { code }

    public struct Crop: Hashable, Sendable {
        public let left: Int
        public let top: Int
        public let right: Int
        public let bottom: Int
    }
}

public enum SeedOcrClient {
    /// Decode RGBA from a CGImage and recognize seed codes.
    public static func recognize(cgImage: CGImage) throws -> [RecognizedSeed] {
        let width = cgImage.width
        let height = cgImage.height
        guard width > 0, height > 0 else { throw SeedFinderEngineError.invalidArgument }
        var data = [UInt8](repeating: 0, count: width * height * 4)
        let colorSpace = CGColorSpaceCreateDeviceRGB()
        let bitmapInfo = CGBitmapInfo.byteOrder32Big.rawValue | CGImageAlphaInfo.premultipliedLast.rawValue
        guard let context = CGContext(
            data: &data,
            width: width,
            height: height,
            bitsPerComponent: 8,
            bytesPerRow: width * 4,
            space: colorSpace,
            bitmapInfo: bitmapInfo
        ) else { throw SeedFinderEngineError.internalFailure }
        context.draw(cgImage, in: CGRect(x: 0, y: 0, width: width, height: height))
        let packet = try enginePacket { out, length in
            data.withUnsafeBytes { bytes in
                seedfinder_recognize_seeds(
                    bytes.bindMemory(to: UInt8.self).baseAddress,
                    bytes.count,
                    width,
                    height,
                    out,
                    length
                )
            }
        }
        let decoded = try JSONDecoder().decode([WireSeed].self, from: packet)
        return decoded.map {
            RecognizedSeed(
                code: $0.code,
                crop: .init(
                    left: $0.crop.left, top: $0.crop.top,
                    right: $0.crop.right, bottom: $0.crop.bottom
                )
            )
        }
    }

#if canImport(UIKit)
    public static let maxImageSide = 3200

    public static func recognize(_ image: UIImage) async throws -> [RecognizedSeed] {
        guard let cgImage = normalizedCGImage(from: image) else {
            throw SeedFinderEngineError.invalidArgument
        }
        var seeds = try await Task.detached {
            try recognize(cgImage: cgImage)
        }.value
        for index in seeds.indices {
            seeds[index].cropImage = cropPreview(cgImage: cgImage, crop: seeds[index].crop)
        }
        return seeds
    }

    /// Normalizes EXIF orientation to `.up` and clamps huge screenshots to
    /// `maxImageSide` (matching `web-v2/src/features/analyze/screenshot/seed-ocr/read-image.ts`).
    public static func normalizedCGImage(from image: UIImage) -> CGImage? {
        let size = CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
        guard size.width > 0, size.height > 0 else { return image.cgImage }
        let longest = max(size.width, size.height)
        let needsScale = longest > CGFloat(maxImageSide)
        if image.imageOrientation == .up, !needsScale, let raw = image.cgImage {
            return raw
        }
        let ratio = needsScale ? CGFloat(maxImageSide) / longest : 1
        let target = CGSize(
            width: max(1, (size.width * ratio).rounded()),
            height: max(1, (size.height * ratio).rounded())
        )
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = false
        let rendered = UIGraphicsImageRenderer(size: target, format: format).image { _ in
            image.draw(in: CGRect(origin: .zero, size: target))
        }
        return rendered.cgImage
    }

    private static func cropPreview(cgImage: CGImage, crop: RecognizedSeed.Crop) -> UIImage? {
        let pad = max(2, Int(Double(crop.bottom - crop.top + 1) * 0.4))
        let left = max(0, crop.left - pad)
        let top = max(0, crop.top - pad)
        let right = min(cgImage.width - 1, crop.right + pad)
        let bottom = min(cgImage.height - 1, crop.bottom + pad)
        let rect = CGRect(
            x: left, y: top,
            width: max(1, right - left + 1),
            height: max(1, bottom - top + 1)
        )
        guard let cropped = cgImage.cropping(to: rect) else { return nil }
        return UIImage(cgImage: cropped, scale: 1, orientation: .up)
    }
#endif

    private struct WireSeed: Decodable {
        let code: String
        let crop: WireCrop
    }
    private struct WireCrop: Decodable {
        let left: Int
        let top: Int
        let right: Int
        let bottom: Int
    }
}
