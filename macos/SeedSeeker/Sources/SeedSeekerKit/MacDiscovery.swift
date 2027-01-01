// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

struct MacDiscovery: View {
    let session: ClusterSession
    private var helper: ClusterHelper { session.helper }

    var body: some View {
        if session.hasFinders { NetworkNotice("Stop running searches before helping.") }
        if let error = helper.error { NetworkNotice(error) }
        HStack {
            NetworkHeading("Nearby controllers", "network")
            Spacer()
            if helper.discovering { ProgressView().controlSize(.small) }
            Button("Refresh", systemImage: "arrow.clockwise", action: helper.refreshDiscovery)
                .labelStyle(.iconOnly).disabled(helper.discovering)
                .keyboardShortcut("r").help("Refresh  ⌘R")
        }
        if helper.discovered.isEmpty {
            Text(helper.discovering ? "Looking on your LAN and tailnet…" : "No controllers found on your LAN or tailnet.")
                .foregroundStyle(.secondary)
        }
        ForEach(helper.discovered) { host in
            HStack(spacing: 10) {
                Image(systemName: "desktopcomputer").foregroundStyle(.secondary)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: host.name).fontWeight(.medium)
                    if let origin = ClusterLink.sanitizedOrigin(host.origin) {
                        Text(verbatim: origin).font(.callout).foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if !host.compatible { Text("Incompatible version").foregroundStyle(Color.shatteredYellow) }
                }
                Spacer(minLength: 0)
                Text("\(host.sourceLabel) · \(host.peers) \(host.peers == 1 ? "helper" : "helpers")")
                    .font(.callout).foregroundStyle(.secondary)
                Button("Join") { helper.join(address: host.origin) }
                    .disabled(!host.compatible || !helper.canQuickJoin || ClusterLink.sanitizedOrigin(host.origin) == nil)
                    .accessibilityLabel("Join \(host.name)")
            }
        }
        Divider()
        MacJoinControls(cluster: session, enabled: helper.canQuickJoin, manual: true) {
            session.joinHelper(link: $0)
        }
        Divider()
        MacWorkerSettings(helper: helper, workers: Bindable(helper).capacity)
    }
}

struct MacWorkerSettings: View {
    @Bindable var helper: ClusterHelper
    @Binding var workers: Int
    var inspector = false

    var body: some View {
        VStack(alignment: .leading, spacing: inspector ? 12 : 8) {
            HStack {
                Text("Device name")
                TextField("Device name", text: $helper.name)
                    .textFieldStyle(.roundedBorder).labelsHidden().autocorrectionDisabled()
            }
            if !helper.validName { NetworkNotice("Enter a name of 1–40 characters.") }
            HStack {
                Text("CPU workers")
                if !inspector && helper.maxWorkers > 1 { slider }
                Spacer(minLength: inspector ? 0 : 6)
                Text("\(workers) of \(helper.maxWorkers)").monospacedDigit()
                    .foregroundStyle(Color.shatteredYellow).fontWeight(.medium)
                Stepper("CPU workers", value: $workers, in: 1...helper.maxWorkers).labelsHidden()
                    .accessibilityValue("\(workers) of \(helper.maxWorkers)")
            }
            if inspector && helper.maxWorkers > 1 { slider }
            if helper.maxWorkers > 1 {
                HStack(spacing: 8) {
                    if !inspector { Spacer() }
                    Button("One") { workers = 1 }
                    Button("Half") { workers = max(1, helper.maxWorkers / 2) }
                    Button("All") { workers = helper.maxWorkers }
                    Spacer()
                    let free = helper.maxWorkers - workers
                    Text(free == 0 ? "Full CPU" : free == 1 ? "1 core free" : "\(free) cores free")
                        .font(.callout).foregroundStyle(.secondary)
                }.controlSize(.small)
            }
            Text("Trusted hosts only. They see your device name and IP address.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }

    private var slider: some View {
        Slider(value: Binding(get: { Double(workers) }, set: { workers = Int($0) }),
               in: 1...Double(helper.maxWorkers), step: 1)
            .accessibilityLabel("Worker limit").accessibilityValue("\(workers)")
            .help("More workers use more power. Helping continues until you stop or quit.")
    }
}

/// The candidate is held only in memory. Neither a paste nor a scan initiates a connection.
struct MacJoinDraft {
    private(set) var link: ClusterLink?
    private(set) var invalid = false

    mutating func accept(_ value: String, manual: Bool) {
        link = ClusterLink.parseJoin(value)
        if manual, link == nil, let origin = ClusterLink.sanitizedOrigin(value.trimmingCharacters(in: .whitespacesAndNewlines)) {
            link = ClusterLink.parseJoin(origin + "/join")
        }
        invalid = link == nil
    }

    mutating func take() -> ClusterLink? {
        defer { self = Self() }
        return link
    }
}

struct MacJoinControls: View {
    let cluster: ClusterSession
    let enabled: Bool
    let manual: Bool
    let connect: (String) -> Void
    @State private var draft = MacJoinDraft()
    @State private var address = ""
    @State private var scan = false
    @Environment(\.scenePhase) private var phase

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let pending = draft.link {
                HostPreview(origin: pending.origin)
                HStack {
                    Button("Connect") {
                        if enabled, let link = draft.take() { connect(link.value) }
                    }
                    .buttonStyle(.borderedProminent).tint(Color.action).disabled(!enabled)
                    Button("Cancel", action: clear)
                }
            } else {
                if manual {
                    HStack {
                        SecureField("IPv4 address or HTTPS URL", text: Binding(get: { address }, set: { input in
                            if input.contains("#") || input.contains("?") || input.contains("@") { preview(input) }
                            else { address = input }
                        }))
                            .textFieldStyle(.roundedBorder).onSubmit { preview(address) }
                        Button("Review") { preview(address) }.disabled(address.isEmpty)
                    }
                }
                HStack {
                    if manual {
                        Text("Invitation").foregroundStyle(.secondary)
                        Spacer()
                    }
                    PasteButton(payloadType: String.self) { preview($0.first ?? "") }
                        .accessibilityLabel("Paste helper link")
                    Button("QR Image…", systemImage: "qrcode.viewfinder") { scan = true }
                }
                if draft.invalid { NetworkNotice("Use a valid Seed Seeker helper link or private address.") }
            }
        }
        .sheet(isPresented: $scan) { CameraQrScannerSheet(onScan: preview) }
        .onDisappear(perform: clear)
        .onChange(of: phase) { _, phase in if phase != .active { clear() } }
        .onChange(of: cluster.status != nil) { _, active in if active { clear() } }
        .onChange(of: cluster.helper.error) { _, error in if error != nil { clear() } }
        .onChange(of: cluster.helper.status != nil) { _, active in if active { clear() } }
    }

    private func preview(_ raw: String) {
        address = ""
        draft.accept(raw, manual: manual)
    }

    private func clear() {
        address = ""
        draft = MacJoinDraft()
    }
}
#endif
