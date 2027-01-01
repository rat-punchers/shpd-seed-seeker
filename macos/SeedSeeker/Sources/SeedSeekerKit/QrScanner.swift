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

    @State private var reading = false
    @State private var highlighted = false
    @State private var task: Task<Void, Never>?

    public var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            NetworkHeading("Open a helper QR code", "qrcode.viewfinder")
            VStack(spacing: 11) {
                if reading {
                    ProgressView()
                    Text("Reading image…")
                } else {
                    Image(systemName: "photo.on.rectangle.angled").font(.system(size: 36))
                        .foregroundStyle(Color.iris)
                    Text("Drop an image or screenshot here").font(.headline)
                    Text("Up to 20 MB").foregroundStyle(.secondary)
                    HStack {
                        Button("Choose Image…") { showingImporter = true }
                            .buttonStyle(.borderedProminent).tint(Color.action).keyboardShortcut("o")
                        Button("Paste Image") { read(nil) }.keyboardShortcut("v")
                    }
                }
            }
            .frame(maxWidth: .infinity, minHeight: 181)
            .background(Color.iris.opacity(highlighted ? 0.16 : 0.05), in: RoundedRectangle(cornerRadius: 14))
            .overlay(RoundedRectangle(cornerRadius: 14)
                .strokeBorder(Color.iris.opacity(0.6), style: StrokeStyle(lineWidth: 1, dash: [5, 5])))
            .dropDestination(for: URL.self) { urls, _ in
                guard !reading, urls.count == 1, let url = urls.first, url.isFileURL else { return false }
                read(url)
                return true
            } isTargeted: { highlighted = $0 }
            if let decodeError { NetworkNotice(decodeError) }
            HStack(spacing: 18) {
                Label("Scanned locally. Review the host before connecting.", systemImage: "lock")
                    .font(.callout).foregroundStyle(.secondary)
                Spacer()
                Button("Cancel", role: .cancel) { task?.cancel(); dismiss() }.keyboardShortcut(.cancelAction)
            }
        }
        .padding(22).frame(width: 464)
        .background(Color.workspace).tint(Color.iris)
        .onDisappear { task?.cancel() }
        .fileImporter(isPresented: $showingImporter, allowedContentTypes: [.image]) { result in
            switch result {
            case .success(let url): read(url)
            case .failure: decodeError = "Couldn’t open the image. Choose another file."
            }
        }
    }

    private func read(_ url: URL?) {
        guard !reading else { return }
        reading = true
        task = Task {
            defer { reading = false }
            if let url { await decodeImageFile(url) }
            else { await scanClipboardImage() }
        }
    }

    private func decodeImageFile(_ url: URL) async {
        decodeError = nil
        let outcome: FileReadOutcome = await Task.detached {
            let accessing = url.startAccessingSecurityScopedResource()
            defer { if accessing { url.stopAccessingSecurityScopedResource() } }
            guard let values = try? url.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey]),
                  values.isRegularFile == true else { return .decoded(nil) }
            if let size = values.fileSize, size > qrMaxImageBytes {
                return .tooLarge
            }
            guard let handle = try? FileHandle(forReadingFrom: url) else { return .decoded(nil) }
            defer { try? handle.close() }
            guard let data = try? handle.read(upToCount: qrMaxImageBytes + 1) else { return .decoded(nil) }
            if data.count > qrMaxImageBytes { return .tooLarge }
            return .decoded(QrDecoder.decode(imageData: data))
        }.value
        guard !Task.isCancelled else { return }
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
        guard !Task.isCancelled else { return }
        guard let payload else { decodeError = fallback; return }
        guard let parsed = ClusterLink.parseJoin(payload) else {
            decodeError = "That QR code isn’t a valid Seed Seeker helper link."; return
        }
        onScan(parsed.value); dismiss()
    }
}
#endif
