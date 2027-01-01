// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

struct ClusterMetrics: View {
    let rate: Double
    let tested, matches: UInt64

    var body: some View {
        let speed = rate.formatted(.number.precision(.fractionLength(0...1)))
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                metric("Seeds/s", speed)
                Spacer(minLength: 0)
                metric("Tested", tested.formatted())
                Spacer(minLength: 0)
                metric("Matches", matches.formatted())
            }
            VStack {
                LabeledContent("Seeds/s", value: speed)
                LabeledContent("Tested", value: tested.formatted())
                LabeledContent("Matches", value: matches.formatted())
            }
        }
        .monospacedDigit()
        .padding(.vertical, 3)
    }

    private func metric(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title).font(.caption).foregroundStyle(.secondary)
            Text(value).font(.body.weight(.medium))
        }
        .fixedSize()
        .accessibilityElement(children: .combine)
    }
}

struct ClusterPeerSection: View {
    let session: ClusterSession
    let peer: ClusterControllerStatus.Peer

    // Freeze a draft only while editing. Polls still update the activity and
    // statistics without replacing the text or moving the insertion point.
    @State private var editing = false
    @State private var name = ""
    @State private var workers = 1
    @State private var enabled = true
    @State private var confirmForget = false

    private var warning: Color {
        #if os(macOS)
        .secondary
        #else
        .orange
        #endif
    }

    private var icon: String {
        switch peer.kind {
        case "browser": "globe"
        case "headless": "terminal"
        default: "desktopcomputer"
        }
    }

    var body: some View {
        #if os(macOS)
        VStack(alignment: .leading, spacing: 5) { controls }
            .textFieldStyle(.roundedBorder)
        #else
        Section { controls }
        #endif
    }

    @ViewBuilder private var controls: some View {
        HStack {
            Image(systemName: icon)
                #if os(macOS)
                .foregroundStyle(peer.online && peer.enabled ? Color.seedAccent : .secondary)
                #else
                .foregroundStyle(peer.online && peer.enabled ? Color.accentColor : .secondary)
                #endif
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: peer.name).font(.headline)
                Text("\(peer.activity) · \(peer.workers) of \(peer.capacity) workers")
                    .font(.caption).foregroundStyle(.secondary)
            }
            Spacer()
            Button(editing ? "Cancel" : "Edit") {
                if !editing {
                    name = peer.name
                    workers = peer.workers
                    enabled = peer.enabled
                }
                editing.toggle()
            }
            .buttonStyle(.bordered)
            .accessibilityLabel(editing ? "Cancel editing \(peer.name)" : "Edit \(peer.name)")
        }
        #if os(macOS)
        DeviceMetrics(rate: peer.rate, tested: peer.tested, matches: peer.matches)
        #else
        ClusterMetrics(rate: peer.rate, tested: peer.tested, matches: peer.matches)
        #endif
        if let error = peer.error {
            Label(error, systemImage: "exclamationmark.triangle")
                .foregroundStyle(warning)
                .fixedSize(horizontal: false, vertical: true)
        }
        if editing { editor }
    }

    @ViewBuilder private var editor: some View {
        Toggle("Enabled", isOn: $enabled)
        LabeledContent("Device name") {
            TextField("Device name", text: $name)
                .labelsHidden()
                .multilineTextAlignment(.trailing)
                .autocorrectionDisabled()
        }
        if ClusterDeviceName.validated(name) == nil {
            Text("Enter a device name of 1–40 characters.").foregroundStyle(warning)
        }
        Stepper(value: $workers, in: 1...max(1, peer.capacity)) {
            LabeledContent("Workers", value: "\(workers) of \(peer.capacity)")
        }
        Button("Save changes") {
            session.configure(id: peer.id, name: name, workers: workers, enabled: enabled)
            editing = false
        }
        .disabled(!session.online || ClusterDeviceName.validated(name) == nil || workers > peer.capacity)
        Button("Forget helper", role: .destructive) { confirmForget = true }
            .disabled(!session.online)
            .confirmationDialog("Forget \(peer.name)?", isPresented: $confirmForget, titleVisibility: .visible) {
                Button("Forget helper", role: .destructive) { session.forget(id: peer.id) }
            } message: {
                Text("This removes the helper from this session. It can join again later.")
            }
    }
}
