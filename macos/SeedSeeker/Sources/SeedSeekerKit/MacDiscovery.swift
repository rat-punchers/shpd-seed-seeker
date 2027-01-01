// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

struct MacDiscovery: View {
    let session: ClusterSession
    let wide: Bool
    private var helper: ClusterHelper { session.helper }

    var body: some View {
        NetworkBanner(title: "Help another device",
                      subtitle: "Offer CPU time to a controller you trust. Choose how much of this Mac to share.")
        if session.hasFinders { NetworkNotice("Stop all running searches before helping.") }
        if let error = helper.error { NetworkNotice(error) }
        let layout = wide ? AnyLayout(HStackLayout(alignment: .top, spacing: 16)) : AnyLayout(VStackLayout(spacing: 16))
        layout {
            VStack(spacing: 16) {
                nearby
                MacJoinCard(cluster: session, enabled: helper.canQuickJoin, manual: true) {
                    session.joinHelper(link: $0)
                }
            }
            MacWorkerCard(helper: helper, workers: Bindable(helper).capacity)
                .frame(width: wide ? 268 : nil)
        }
    }

    private var nearby: some View {
        NetworkCard {
            HStack {
                NetworkHeading("Nearby controllers", "dot.radiowaves.left.and.right")
                Spacer()
                if helper.discovering { ProgressView().controlSize(.small) }
                Button("Refresh", systemImage: "arrow.clockwise", action: helper.refreshDiscovery)
                    .labelStyle(.iconOnly).disabled(helper.discovering)
                    .keyboardShortcut("r").help("Scan again  ⌘R")
            }
            if helper.discovered.isEmpty {
                Text(helper.discovering ? "Looking on your LAN and tailnet…" : "No controllers nearby")
                    .font(.headline)
                Text("Choose Control → Start hosting on another device, then refresh this list. You can also use an address or invitation below.")
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            ForEach(helper.discovered) { host in
                Divider()
                HStack(spacing: 10) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(verbatim: host.name).font(.headline)
                        if let origin = ClusterLink.sanitizedOrigin(host.origin) {
                            Text(verbatim: origin).font(.caption.monospaced()).foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        Text("\(host.sourceLabel)  ·  \(host.peers) \(host.peers == 1 ? "helper" : "helpers")")
                            .font(.caption).foregroundStyle(Color.iris)
                        if !host.compatible { Text("Incompatible version").foregroundStyle(Color.shatteredYellow) }
                    }
                    Spacer()
                    Button("Join") { helper.join(address: host.origin) }
                        .disabled(!host.compatible || !helper.canQuickJoin || ClusterLink.sanitizedOrigin(host.origin) == nil)
                        .accessibilityLabel("Join \(host.name)")
                }
            }
            if !helper.discovered.isEmpty {
                Text("Only join a trusted network. The controller sees your device name and IP address.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

struct MacWorkerCard: View {
    @Bindable var helper: ClusterHelper
    @Binding var workers: Int
    var body: some View {
        NetworkCard {
            NetworkHeading("This Mac", "desktopcomputer")
            Text("Device name").font(.subheadline.weight(.semibold))
            TextField("Device name", text: $helper.name)
                .textFieldStyle(.roundedBorder).controlSize(.large).autocorrectionDisabled()
            if !helper.validName { NetworkNotice("Enter a name of 1–40 characters.") }
            Divider()
            HStack(alignment: .firstTextBaseline) {
                Text("CPU workers").fontWeight(.medium)
                Spacer()
                Text("\(workers)").font(.title.bold()).foregroundStyle(Color.iris)
                Text("of \(helper.maxWorkers)").monospacedDigit().foregroundStyle(.secondary)
                Stepper("CPU workers", value: $workers, in: 1...helper.maxWorkers).labelsHidden()
                    .accessibilityValue("\(workers) of \(helper.maxWorkers)")
            }
            if helper.maxWorkers > 1 {
                if helper.maxWorkers <= 24 {
                    HStack(spacing: 4) {
                        ForEach(1...helper.maxWorkers, id: \.self) { count in
                            Button {
                                workers = count
                            } label: {
                                RoundedRectangle(cornerRadius: 4)
                                    .fill(count <= workers ? Color.iris : Color.hairline).frame(height: 29)
                            }
                            .buttonStyle(.plain)
                            .help("Use \(count) \(count == 1 ? "worker" : "workers")")
                        }
                    }.accessibilityHidden(true)
                } else {
                    Slider(value: Binding(get: { Double(workers) }, set: { workers = Int($0) }),
                           in: 1...Double(helper.maxWorkers), step: 1)
                        .accessibilityLabel("Worker limit").accessibilityValue("\(workers)")
                }
                HStack(spacing: 6) {
                    Button("One") { workers = 1 }
                    Spacer()
                    Button("Half") { workers = max(1, helper.maxWorkers / 2) }
                    Spacer()
                    Button("All cores") { workers = helper.maxWorkers }
                }
                .buttonStyle(.link).font(.callout)
                let spare = helper.maxWorkers - workers
                Label(spare == 0 ? "Uses every available core" :
                      "\(spare) \(spare == 1 ? "core" : "cores") left for other apps",
                      systemImage: workers == helper.maxWorkers ? "bolt.fill" : "leaf.fill")
                    .font(.callout.weight(.medium))
                    .foregroundStyle(workers == helper.maxWorkers ? Color.shatteredYellow : Color.shatteredMint)
            }
            Text("More workers use more power. Helping runs in the background until you stop or quit.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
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

struct MacJoinCard: View {
    let cluster: ClusterSession
    let enabled: Bool
    let manual: Bool
    let connect: (String) -> Void
    @State private var draft = MacJoinDraft()
    @State private var address = ""
    @State private var scan = false
    @Environment(\.scenePhase) private var phase

    var body: some View {
        NetworkCard {
            NetworkHeading(manual ? "Connect manually" : "Join by invitation", "link")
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
                Text(manual ? "Use a private IPv4 address with an optional port, an HTTPS host or a helper link."
                     : "Paste a helper link or open a QR image to review the host before connecting.")
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                HStack {
                    PasteButton(payloadType: String.self) { preview($0.first ?? "") }
                        .accessibilityLabel("Paste helper link")
                    Button("Open QR Image…", systemImage: "qrcode.viewfinder") { scan = true }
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
