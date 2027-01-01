// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
import Network
import SwiftUI
import UIKit

extension ClusterSession {
    var bindsToLoopback: Bool {
        IPv4Address(hostAddress.trimmingCharacters(in: .whitespacesAndNewlines))?.rawValue.first == 127
    }

    // The running controller can be external or have a different address from the bind field.
    var hasLoopbackOrigin: Bool {
        guard let origin, let host = URLComponents(string: origin)?.host else { return false }
        return IPv4Address(host)?.rawValue.first == 127 || host.lowercased() == "localhost" || host == "[::1]"
    }
}

struct ControllerDashboard: View {
    let session: ClusterSession
    let status: ClusterControllerStatus
    @State private var confirm = false
    @State private var copied = false
    private var stopTitle: String { status.hosting ? "Stop hosting" : "Disconnect" }

    var body: some View {
        VStack(spacing: 16) {
            NetworkStatusTitle(title: status.title, caption: status.hosting ? "Local controller" : "External controller")
            NetworkColumns {
                NetworkPanel {
                    HStack {
                        NetworkHeading("Controller")
                        Spacer()
                        if !session.online { ProgressView() }
                    }
                    if let origin = session.origin {
                        Text(verbatim: origin).font(.callout.monospacedDigit()).textSelection(.enabled).privacySensitive()
                        Button(copied ? "Copied" : "Copy address", systemImage: copied ? "checkmark" : "doc.on.doc") {
                            UIPasteboard.general.string = origin
                            copied = true
                        }
                        .buttonStyle(.bordered)
                        .task(id: copied) {
                            guard copied else { return }
                            do { try await Task.sleep(for: .seconds(2)) } catch { return }
                            copied = false
                        }
                    }
                    if let error = session.error { NetworkNote(error, warning: true) }
                    if !status.searching {
                        NetworkNote("Start a search in Finder. Local scans use your worker count and GPU settings.", "magnifyingglass")
                    }
                    NetworkNote(status.searching ? "Leaving the app ends this session and cancels the search."
                                : "Leaving the app ends this session.", "iphone")
                    Button(role: .destructive) {
                        session.refresh()
                        if session.controlsSearch { confirm = true } else { session.disconnect() }
                    } label: {
                        Label(stopTitle, systemImage: "stop.fill").frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered).controlSize(.large)
                    .confirmationDialog("\(stopTitle) and cancel the distributed search?", isPresented: $confirm,
                                        titleVisibility: .visible) {
                        Button("\(stopTitle) and cancel search", role: .destructive) { session.disconnect() }
                    }
                }
                if status.state != .connecting {
                    NetworkPanel {
                        NetworkHeading(status.searching ? "Current search" : "Search totals")
                        NetworkMetrics(rate: status.liveRate, tested: status.tested, matches: status.matches)
                        if status.waiting { NetworkNote("Enable this device or a helper to continue.", warning: true) }
                        Divider()
                        Toggle("Scan on this device", isOn: Binding(get: { status.local }, set: session.setLocal))
                            .tint(IOSDesign.accent)
                        NetworkMetrics(rate: status.localRate, tested: status.localTested, matches: status.localMatches)
                    }
                }
            } right: {
                if status.state != .connecting {
                    NetworkPanel {
                        NetworkHeading("Helpers · \(status.onlineHelperCount) online")
                        if session.hasLoopbackOrigin {
                            Text("Only this device can reach this address.")
                                .font(.subheadline).foregroundStyle(.secondary)
                            NetworkNote(status.hosting ? "To invite helpers, stop hosting and bind to a LAN or tailnet address."
                                        : "Ask the host for a LAN or tailnet address to share with helpers.")
                        } else {
                            Text(status.hosting ? "Other devices on your LAN or tailnet can find this host or use its address."
                                 : "Share the host address with helpers on your private network.")
                                .font(.subheadline).foregroundStyle(.secondary)
                            NetworkNote("Only invite people you trust. They receive your search query and return matching seeds.", "lock.shield")
                        }
                    }
                    ForEach(status.peers) { peer in PeerControls(session: session, peer: peer) }
                }
            }
            .padding(.horizontal, 18)
        }
    }
}

struct PeerControls: View {
    let session: ClusterSession
    let peer: ClusterControllerStatus.Peer
    @State private var editing = false
    @State private var name = ""
    @State private var workers = 1
    @State private var enabled = true
    @State private var confirm = false

    private var symbol: String {
        switch peer.kind {
        case "browser": "globe"
        case "headless": "terminal"
        default: "desktopcomputer"
        }
    }

    var body: some View {
        NetworkPanel {
            HStack {
                Label {
                    NetworkHeading(peer.name)
                } icon: {
                    Image(systemName: symbol).foregroundStyle(peer.online && peer.enabled ? IOSDesign.accent : .secondary)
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
            Text("\(peer.activity) · \(peer.workers) of \(peer.capacity) workers").font(.subheadline).foregroundStyle(.secondary)
            NetworkMetrics(rate: peer.rate, tested: peer.tested, matches: peer.matches)
            if let error = peer.error { NetworkNote(error, warning: true) }
            if editing {
                Divider()
                Toggle("Enabled", isOn: $enabled).tint(IOSDesign.accent)
                TextField("Device name", text: $name).networkField()
                if ClusterDeviceName.validated(name) == nil {
                    NetworkNote("Enter a device name of 1–40 characters.", warning: true)
                }
                Stepper("Workers · \(workers) of \(peer.capacity)", value: $workers, in: 1...max(1, peer.capacity))
                NetworkAction("Save changes", "checkmark") {
                    session.configure(id: peer.id, name: name, workers: workers, enabled: enabled)
                    editing = false
                }.disabled(!session.online || ClusterDeviceName.validated(name) == nil || workers > peer.capacity)
                Button("Forget helper", role: .destructive) { confirm = true }
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .disabled(!session.online)
                    .confirmationDialog("Forget \(peer.name)?", isPresented: $confirm, titleVisibility: .visible) {
                        Button("Forget helper", role: .destructive) { session.forget(id: peer.id) }
                    } message: {
                        Text("This removes the helper from this session. It can join again later.")
                    }
            }
        }
    }
}

struct HelpingDashboard: View {
    let helper: ClusterHelper
    let status: ClusterStatus
    var body: some View {
        VStack(spacing: 16) {
            NetworkStatusTitle(title: status.state.title, caption: helper.activeTitle ?? "Helping a host")
            NetworkColumns {
                NetworkPanel {
                    NetworkHeading("Your contribution")
                    NetworkMetrics(rate: status.rate, tested: status.tested, matches: status.matches)
                    Divider()
                    LabeledContent("Active workers", value: "\(status.active) of \(status.workers)")
                    ProgressView(value: Double(status.active), total: Double(max(1, status.workers)))
                        .tint(IOSDesign.accent).accessibilityHidden(true)
                    LabeledContent("Worker limit", value: status.capacity.formatted())
                }
            } right: {
                NetworkPanel {
                    NetworkHeading(status.name)
                    if let host = helper.host {
                        LabeledContent("Host") { Text(verbatim: host).font(.callout.monospacedDigit()).privacySensitive() }
                    }
                    if let error = helper.error { NetworkNote(error, warning: true) }
                    NetworkNote("Helping keeps the screen awake and uses battery. Switching apps stops this session.", "battery.75percent")
                    Button(role: .destructive, action: helper.stop) {
                        Label("Stop helping", systemImage: "stop.fill").frame(maxWidth: .infinity)
                    }.buttonStyle(.bordered).controlSize(.large)
                }
            }.padding(.horizontal, 18)
        }
    }
}
#endif
