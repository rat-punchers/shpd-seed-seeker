// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
#if os(iOS)
import CoreImage
#endif
#if canImport(Vision)
import Vision
#endif

/// Decodes QR codes from image data using Apple's built-in Vision framework.
public enum QrDecoder {
    /// Decodes all non-empty QR payloads present in `imageData`.
    public static func decodeAll(imageData: Data) -> [String] {
        guard !imageData.isEmpty else { return [] }
        #if canImport(Vision)
        let request = VNDetectBarcodesRequest()
        request.symbologies = [.qr]
        let handler = VNImageRequestHandler(data: imageData, options: [:])
        let completed = (try? handler.perform([request])) != nil
        let payloads: [String] = (completed ? request.results ?? [] : []).compactMap { observation in
            let value = observation.payloadStringValue?.trimmingCharacters(in: .whitespacesAndNewlines)
            return value?.isEmpty == false ? value : nil
        }
        #if os(iOS)
        if payloads.isEmpty { return decodeWithCoreImage(imageData) }
        #endif
        return payloads
        #else
        return []
        #endif
    }

    #if os(iOS)
    /// Vision can return no observations for a valid QR image on iOS.
    /// Only retry empty scans, preserving Vision's payload order on success.
    private static func decodeWithCoreImage(_ data: Data) -> [String] {
        guard let image = CIImage(data: data, options: [.applyOrientationProperty: true]) else { return [] }
        #if targetEnvironment(simulator)
        let context = CIContext(options: [.useSoftwareRenderer: true])
        #else
        let context = CIContext()
        #endif
        let detector = CIDetector(ofType: CIDetectorTypeQRCode, context: context,
                                  options: [CIDetectorAccuracy: CIDetectorAccuracyHigh])
        return (detector?.features(in: image) ?? []).compactMap { feature in
            let value = (feature as? CIQRCodeFeature)?.messageString?.trimmingCharacters(in: .whitespacesAndNewlines)
            return value?.isEmpty == false ? value : nil
        }
    }
    #endif

    /// Returns the first decoded QR payload matching `preferring`, falling back
    /// to the first non-empty QR payload if none match.
    public static func decode(
        imageData: Data,
        preferring predicate: (String) -> Bool
    ) -> String? {
        selectPayload(from: decodeAll(imageData: imageData), preferring: predicate)
    }

    /// Returns the first valid Seed Seeker helper link in `imageData`, falling
    /// back to the first non-empty QR payload so invalid QR images still report
    /// a helpful error.
    public static func decode(imageData: Data) -> String? {
        decode(imageData: imageData) { ClusterLink.parseJoin($0) != nil }
    }

    static func selectPayload(
        from payloads: [String],
        preferring predicate: (String) -> Bool = { ClusterLink.parseJoin($0) != nil }
    ) -> String? {
        payloads.first(where: predicate) ?? payloads.first
    }
}
