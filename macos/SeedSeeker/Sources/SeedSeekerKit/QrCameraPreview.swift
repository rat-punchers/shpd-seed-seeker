// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
@preconcurrency import AVFoundation
import SwiftUI
import UIKit

struct QrCameraPreview: UIViewControllerRepresentable {
    let onDetect: @MainActor (String) -> Void
    let onInvalid: @MainActor (String?) -> Void

    func makeUIViewController(context: Context) -> QrCameraViewController {
        QrCameraViewController(onDetect: onDetect, onInvalid: onInvalid)
    }

    func updateUIViewController(_ controller: QrCameraViewController, context: Context) {}
}

final class QrCameraViewController: UIViewController {
    private let runner: QrCaptureRunner
    private var previewLayer: AVCaptureVideoPreviewLayer?

    init(onDetect: @escaping @MainActor (String) -> Void, onInvalid: @escaping @MainActor (String?) -> Void) {
        runner = QrCaptureRunner(onDetect: onDetect, onInvalid: onInvalid)
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        let layer = AVCaptureVideoPreviewLayer(session: runner.session)
        layer.videoGravity = .resizeAspectFill
        layer.frame = view.bounds
        view.layer.addSublayer(layer)
        previewLayer = layer
    }

    override func viewDidLayoutSubviews() { super.viewDidLayoutSubviews(); previewLayer?.frame = view.bounds }
    override func viewWillAppear(_ animated: Bool) { super.viewWillAppear(animated); runner.start() }
    override func viewWillDisappear(_ animated: Bool) { super.viewWillDisappear(animated); runner.stop() }
}

private final class QrCaptureRunner: NSObject, AVCaptureMetadataOutputObjectsDelegate, @unchecked Sendable {
    let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "dev.seedseeker.qr-camera")
    private let onDetect: @MainActor (String) -> Void
    private let onInvalid: @MainActor (String?) -> Void
    private var configured = false
    private var emitted = false
    private var lastInvalidPayload: String?

    init(onDetect: @escaping @MainActor (String) -> Void, onInvalid: @escaping @MainActor (String?) -> Void) {
        self.onDetect = onDetect
        self.onInvalid = onInvalid
    }

    func start() {
        queue.async { [self] in
            if !configured { configure(); configured = true }
            emitted = false
            lastInvalidPayload = nil
            let clear = onInvalid
            Task { @MainActor in clear(nil) }
            if !session.isRunning { session.startRunning() }
        }
    }

    func stop() {
        queue.async { [self] in
            lastInvalidPayload = nil
            if session.isRunning { session.stopRunning() }
        }
    }

    private func configure() {
        guard let device = AVCaptureDevice.default(for: .video),
              let input = try? AVCaptureDeviceInput(device: device),
              session.canAddInput(input) else { return }
        session.beginConfiguration()
        session.addInput(input)
        let output = AVCaptureMetadataOutput()
        if session.canAddOutput(output) {
            session.addOutput(output)
            output.setMetadataObjectsDelegate(self, queue: queue)
            if output.availableMetadataObjectTypes.contains(.qr) { output.metadataObjectTypes = [.qr] }
        }
        session.commitConfiguration()
    }

    func metadataOutput(
        _ output: AVCaptureMetadataOutput,
        didOutput metadataObjects: [AVMetadataObject],
        from connection: AVCaptureConnection
    ) {
        guard !emitted else { return }
        let payloads = metadataObjects.compactMap { object -> String? in
            guard let readable = object as? AVMetadataMachineReadableCodeObject, readable.type == .qr,
                  let value = readable.stringValue?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !value.isEmpty else { return nil }
            return value
        }
        guard !payloads.isEmpty else {
            if lastInvalidPayload != nil {
                lastInvalidPayload = nil
                let callback = onInvalid
                Task { @MainActor in callback(nil) }
            }
            return
        }
        if let valid = payloads.compactMap(ClusterLink.parseJoin).first {
            emitted = true
            lastInvalidPayload = nil
            session.stopRunning()
            let callback = onDetect
            Task { @MainActor in callback(valid.value) }
            return
        }
        if let first = payloads.first, lastInvalidPayload != first {
            lastInvalidPayload = first
            let callback = onInvalid
            Task { @MainActor in callback("That QR code isn’t a valid Seed Seeker helper link.") }
        }
    }
}
#endif
