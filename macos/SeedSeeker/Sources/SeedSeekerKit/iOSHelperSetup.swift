// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
import SwiftUI

struct HelperSetup: View {
    let session: ClusterSession
    private var helper: ClusterHelper { session.helper }
    @State private var scanned = false
    @State private var invite: HelperInvitation?
    @State private var address = ""
    @State private var invalid = false
    @State private var camera = false
    @State private var scannedLink: String?
    @Environment(\.scenePhase) private var phase

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            if session.hasFinders { NetworkNote("Stop the search in Finder before helping.", warning: true) }
            if let error = helper.error { NetworkNote(error, warning: true) }
            NetworkColumns {
                NetworkPanel {
                    NetworkHeading("Nearby controllers", "dot.radiowaves.left.and.right", NetworkInk.mint)
                    if helper.discovering {
                        HStack {
                            ProgressView()
                            Text("Scanning LAN and tailnet…").font(.subheadline)
                        }
                    } else {
                        if !scanned || helper.discovered.isEmpty {
                            Text(scanned ? "No hosts found. Check that the other device is hosting on your network."
                                 : "Find a device hosting Seed Seeker on your LAN or tailnet.")
                                .font(.subheadline).foregroundStyle(.secondary)
                        } else {
                            ForEach(helper.discovered) { host in
                                Divider()
                                nearby(host)
                            }
                        }
                        NetworkAction(scanned ? "Scan again" : "Find nearby hosts", "antenna.radiowaves.left.and.right",
                                      color: NetworkInk.mint) {
                            scanned = true
                            helper.refreshDiscovery()
                        }
                    }
                }
                DeviceSettings(helper: helper, workers: Bindable(helper).capacity)
            } right: {
                NetworkPanel {
                    NetworkHeading("Join with a link", "link", NetworkInk.lilac)
                    InviteActions(onPaste: accept, scan: { camera = true })
                    Divider()
                    Text("Or enter a host address").font(.subheadline.weight(.semibold))
                    SecureField("192.168.1.20:46003", text: Binding(
                        get: { address },
                        set: { value in
                            if value.contains(where: { "?#@".contains($0) }) {
                                address = ""
                                accept(value)
                            } else {
                                address = value
                                invalid = false
                            }
                        }
                    ))
                    .textContentType(.none).keyboardType(.URL).networkField().accessibilityLabel("Host address")
                    .submitLabel(.continue).onSubmit { accept(address) }
                    if let target = HelperInvitation.parse(address, allowHTTPSOrigin: true) {
                        Text(verbatim: target.link.origin).font(.caption.monospaced()).privacySensitive()
                    }
                    if invalid { NetworkNote(HelperInvitation.invalidMessage, warning: true) }
                    Button("Review host") { accept(address) }
                        .buttonStyle(.bordered).frame(maxWidth: .infinity)
                        .disabled(address.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    NetworkNote("Enter a private IPv4 address with an optional port or an HTTPS host. Use Paste for private links.", "lock.shield")
                }
            }
        }
        .sheet(isPresented: $camera, onDismiss: {
            if let scannedLink { accept(scannedLink) }
            scannedLink = nil
        }) { NetworkScanner { scannedLink = $0 } }
        .sheet(item: $invite) { pending in
            JoinReview(session: session, invite: pending, community: false)
        }
        .onChange(of: phase) { _, value in
            if value != .active {
                invite = nil
                scannedLink = nil
                if value == .background { scanned = false; address = "" }
            }
        }
    }

    private func accept(_ text: String) {
        guard phase == .active else { return }
        invite = HelperInvitation.parse(text, allowHTTPSOrigin: true)
        invalid = invite == nil
    }

    private func nearby(_ host: ClusterDiscoveredHost) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(verbatim: host.name).font(.headline)
                Spacer()
                Text(host.sourceLabel).foregroundStyle(NetworkInk.mint).font(.caption.bold())
            }
            if let target = HelperInvitation.parse(host.origin, allowHTTPSOrigin: true)?.link {
                Text(verbatim: target.origin).font(.caption.monospaced()).foregroundStyle(.secondary)
                HStack {
                    Text("\(host.peers) \(host.peers == 1 ? "helper" : "helpers")").font(.footnote)
                    Spacer()
                    Button("Join") { accept(host.origin) }
                        .buttonStyle(.bordered).disabled(!host.compatible || !helper.canQuickJoin)
                        .accessibilityLabel("Join \(host.name)")
                }
                if !host.compatible { NetworkNote("Incompatible version", warning: true) }
            } else {
                NetworkNote("Invalid host address", warning: true)
            }
        }
    }
}

struct DeviceSettings: View {
    @Bindable var helper: ClusterHelper
    @Binding var workers: Int
    var body: some View {
        NetworkPanel {
            NetworkHeading("This device", "cpu", NetworkInk.mint)
            TextField("Device name", text: $helper.name)
                .networkField().accessibilityLabel("Device name").privacySensitive()
            if !helper.validName { NetworkNote("Enter a device name of 1–40 characters.", warning: true) }
            Stepper(value: $workers, in: 1...helper.maxWorkers) {
                VStack(alignment: .leading) {
                    Text("CPU workers").font(.subheadline.weight(.medium))
                    Text("\(workers) of \(helper.maxWorkers)").font(.subheadline.monospacedDigit())
                        .foregroundStyle(NetworkInk.mint)
                }
            }
            NetworkNote("More workers use more battery. Switching apps stops helping.", "battery.75percent")
        }
    }
}

struct InviteActions: View {
    let onPaste: (String) -> Void
    let scan: () -> Void
    @Environment(\.dynamicTypeSize) private var type
    var body: some View {
        let layout = type.isAccessibilitySize ? AnyLayout(VStackLayout()) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            PasteButton(payloadType: String.self) { values in onPaste(values.first ?? "") }
                .accessibilityLabel("Paste helper link")
            Button(action: scan) { Label("Scan QR", systemImage: "qrcode.viewfinder") }
        }
        .buttonStyle(.bordered)
        .controlSize(.large)
        .frame(maxWidth: .infinity)
    }
}
#endif
