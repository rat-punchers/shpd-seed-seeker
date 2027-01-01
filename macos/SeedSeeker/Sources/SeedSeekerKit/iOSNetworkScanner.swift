// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
@preconcurrency import AVFoundation
import PhotosUI
import SwiftUI

struct NetworkScanner: View {
    enum Camera { case preparing, ready, unavailable, denied }
    let onScan: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    @State private var camera: Camera = .preparing
    @State private var photo: PhotosPickerItem?
    @State private var error: String?
    @State private var finished = false

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                if camera == .preparing {
                    ProgressView("Preparing camera…").frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    if camera == .ready, phase == .active, photo == nil {
                        ZStack {
                            QrCameraPreview(onDetect: finish, onInvalid: { error = $0 })
                            Image(systemName: "viewfinder").resizable().scaledToFit()
                                .foregroundStyle(NetworkInk.gold).opacity(0.85)
                                .frame(maxWidth: 270, maxHeight: 270)
                                .accessibilityHidden(true)
                        }.clipShape(.rect(cornerRadius: 28)).padding(18)
                    }
                    ScrollView {
                        if camera != .ready {
                            NetworkBanner(art: "NightMarket", title: "Scan an invite", caption: "Seed Seeker QR codes")
                        }
                        NetworkPanel {
                            if camera == .ready {
                                NetworkHeading("Center the code in the frame", "qrcode.viewfinder")
                            } else {
                                NetworkHeading(camera == .denied ? "Camera access denied" : "Camera unavailable",
                                               "camera.fill", NetworkInk.lilac)
                                Text(camera == .denied ? "Allow camera access in Settings or choose a saved QR code."
                                     : "Choose a QR code from Photos to review its host.")
                                    .font(.subheadline).foregroundStyle(.secondary)
                            }
                            if let error { NetworkNote(error, warning: true) }
                            if photo != nil { ProgressView("Reading image…") }
                            PhotosPicker(selection: $photo, matching: .images) {
                                Label("Scan from Photos", systemImage: "photo").font(.headline)
                                    .frame(maxWidth: .infinity, minHeight: 44)
                            }
                            .buttonStyle(.bordered).disabled(photo != nil)
                            NetworkNote("Images are read on this device. You confirm the host before connecting.", "lock.shield")
                        }.padding(18)
                    }
                    .frame(maxHeight: camera == .ready ? 270 : .infinity)
                }
            }
            .background(NetworkInk.night)
            .navigationTitle("Scan QR code").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
            .task {
                guard AVCaptureDevice.default(for: .video) != nil else { camera = .unavailable; return }
                switch AVCaptureDevice.authorizationStatus(for: .video) {
                case .authorized: camera = .ready
                case .notDetermined: camera = await AVCaptureDevice.requestAccess(for: .video) ? .ready : .denied
                case .denied, .restricted: camera = .denied
                @unknown default: camera = .unavailable
                }
            }
            .task(id: photo) {
                guard let photo else { return }
                error = nil
                defer { if self.photo == photo { self.photo = nil } }
                guard let data = try? await photo.loadTransferable(type: Data.self) else {
                    error = "Couldn’t load the photo. Choose a different image."
                    return
                }
                guard data.count <= 20 * 1024 * 1024 else { error = "Choose an image under 20 MB."; return }
                guard let value = await Task.detached(operation: { QrDecoder.decode(imageData: data) }).value else {
                    error = "No QR code found. Try a clearer image."
                    return
                }
                if !Task.isCancelled { finish(value) }
            }
        }.presentationBackground(NetworkInk.night)
    }

    private func finish(_ value: String) {
        guard phase == .active, !finished else { return }
        guard let link = ClusterLink.parseJoin(value) else { error = HelperInvitation.invalidMessage; return }
        finished = true
        onScan(link.value)
        dismiss()
    }
}
#endif
