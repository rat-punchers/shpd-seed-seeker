// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
@preconcurrency import AVFoundation
import PhotosUI
import UIKit
#elseif os(macOS)
import AppKit
#endif

private let qrMaxImageBytes = 20 * 1024 * 1024

#if os(iOS)
/// Live camera QR scanner sheet with automatic photo-library fallback on Simulator
/// or when camera permission is unavailable.
public struct CameraQrScannerSheet: View {
    private enum CameraState { case checking, ready, denied, unavailable }

    private let onScan: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var cameraState: CameraState = .checking
    @State private var pickedPhoto: PhotosPickerItem?
    @State private var decodeError: String?

    public init(onScan: @escaping (String) -> Void) { self.onScan = onScan }

    public var body: some View {
        NavigationStack {
            Group {
                switch cameraState {
                case .checking:
                    ProgressView("Preparing camera…")
                case .ready:
                    ZStack(alignment: .bottom) {
                        QrCameraPreview(
                            onDetect: { payload in onScan(payload); dismiss() },
                            onInvalid: { message in decodeError = message }
                        )
                        .ignoresSafeArea(edges: .bottom)
                        VStack(spacing: 8) {
                            if let decodeError {
                                Label(decodeError, systemImage: "exclamationmark.triangle")
                                    .font(.footnote)
                                    .foregroundStyle(.orange)
                                    .padding(.horizontal, 14).padding(.vertical, 8)
                                    .background(.ultraThinMaterial, in: Capsule())
                            }
                            Text("Point the camera at a Seed Seeker share QR code.")
                                .font(.footnote)
                                .padding(.horizontal, 14).padding(.vertical, 8)
                                .background(.ultraThinMaterial, in: Capsule())
                        }
                        .padding(.bottom, 24)
                    }
                case .denied:
                    fallbackView(
                        title: "Camera access denied",
                        message: "Enable camera access in Settings, or scan a QR code from your Photos."
                    )
                case .unavailable:
                    fallbackView(
                        title: "Camera unavailable",
                        message: "No camera is available on this device. Scan a QR code from your Photos instead."
                    )
                }
            }
            .navigationTitle("Scan QR Code")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .topBarTrailing) {
                    PhotosPicker(selection: $pickedPhoto, matching: .images) {
                        Label("Photo", systemImage: "photo")
                    }
                }
            }
            .task { await checkCameraAuthorization() }
            .onChange(of: pickedPhoto) { _, item in
                guard let item else { return }
                Task { await decodePickedPhoto(item) }
            }
        }
    }

    private func fallbackView(title: String, message: String) -> some View {
        ContentUnavailableView {
            Label(title, systemImage: "qrcode.viewfinder")
        } description: {
            VStack(spacing: 8) {
                Text(message)
                if let decodeError { Text(decodeError).foregroundStyle(.orange) }
            }
        } actions: {
            PhotosPicker(selection: $pickedPhoto, matching: .images) {
                Label("Scan from Photo", systemImage: "photo")
            }
            .buttonStyle(.borderedProminent)
        }
    }

    private func checkCameraAuthorization() async {
        guard AVCaptureDevice.default(for: .video) != nil else { cameraState = .unavailable; return }
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized: cameraState = .ready
        case .notDetermined: cameraState = await AVCaptureDevice.requestAccess(for: .video) ? .ready : .denied
        case .denied, .restricted: cameraState = .denied
        @unknown default: cameraState = .unavailable
        }
    }

    private func decodePickedPhoto(_ item: PhotosPickerItem) async {
        defer { pickedPhoto = nil }
        decodeError = nil
        guard let data = try? await item.loadTransferable(type: Data.self) else {
            decodeError = "Could not load the selected photo."; return
        }
        guard data.count <= qrMaxImageBytes else {
            decodeError = "That photo is too large to scan."; return
        }
        let decoded = await Task.detached { QrDecoder.decode(imageData: data) }.value
        guard let decoded else { decodeError = "No QR code found in that photo."; return }
        guard let parsed = ClusterLink.parseJoin(decoded) else {
            decodeError = "That QR code isn’t a valid Seed Seeker helper link."; return
        }
        onScan(parsed.value); dismiss()
    }
}
#elseif os(macOS)
/// macOS QR scanner sheet that decodes a QR code from an image file or the clipboard.
public struct CameraQrScannerSheet: View {
    private enum FileReadOutcome: Sendable { case decoded(String?), tooLarge }

    private let onScan: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var showingImporter = false
    @State private var decodeError: String?

    public init(onScan: @escaping (String) -> Void) { self.onScan = onScan }

    public var body: some View {
        VStack(spacing: 16) {
            Image(systemName: "qrcode.viewfinder").font(.system(size: 40)).foregroundStyle(Color.accentColor)
            Text("Scan QR Code").font(.headline)
            Text("Choose an image or screenshot containing a Seed Seeker share QR code, or scan an image from your clipboard.")
                .font(.callout).foregroundStyle(.secondary).multilineTextAlignment(.center)
            if let decodeError {
                Label(decodeError, systemImage: "exclamationmark.triangle").font(.caption).foregroundStyle(.orange)
            }
            HStack(spacing: 10) {
                Button("Choose Image…") { showingImporter = true }.buttonStyle(.borderedProminent)
                Button("Paste Image") { Task { await scanClipboardImage() } }.buttonStyle(.bordered)
                Button("Cancel", role: .cancel) { dismiss() }
            }
        }
        .padding(24)
        .frame(width: 400)
        .fileImporter(isPresented: $showingImporter, allowedContentTypes: [.image]) { result in
            switch result {
            case .success(let url): Task { await decodeImageFile(url) }
            case .failure(let error): decodeError = error.localizedDescription
            }
        }
    }

    private func decodeImageFile(_ url: URL) async {
        decodeError = nil
        let outcome: FileReadOutcome = await Task.detached {
            let accessing = url.startAccessingSecurityScopedResource()
            defer { if accessing { url.stopAccessingSecurityScopedResource() } }
            if let size = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize, size > qrMaxImageBytes {
                return .tooLarge
            }
            guard let handle = try? FileHandle(forReadingFrom: url) else { return .decoded(nil) }
            defer { try? handle.close() }
            guard let data = try? handle.read(upToCount: qrMaxImageBytes + 1) else { return .decoded(nil) }
            if data.count > qrMaxImageBytes { return .tooLarge }
            return .decoded(QrDecoder.decode(imageData: data))
        }.value
        switch outcome {
        case .tooLarge: decodeError = "That image file is too large to scan (max 20 MB)."
        case .decoded(let payload): finish(payload, fallback: "No QR code found in that image.")
        }
    }

    private func scanClipboardImage() async {
        decodeError = nil
        let pasteboard = NSPasteboard.general
        guard let data = pasteboard.data(forType: .png) ?? pasteboard.data(forType: .tiff) else {
            decodeError = "No image found on the clipboard."; return
        }
        guard data.count <= qrMaxImageBytes else {
            decodeError = "The clipboard image is too large to scan (max 20 MB)."; return
        }
        let decoded = await Task.detached { QrDecoder.decode(imageData: data) }.value
        finish(decoded, fallback: "No QR code found in the clipboard image.")
    }

    private func finish(_ payload: String?, fallback: String) {
        guard let payload else { decodeError = fallback; return }
        guard let parsed = ClusterLink.parseJoin(payload) else {
            decodeError = "That QR code isn’t a valid Seed Seeker helper link."; return
        }
        onScan(parsed.value); dismiss()
    }
}
#endif
