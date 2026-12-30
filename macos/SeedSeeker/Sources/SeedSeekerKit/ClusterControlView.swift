// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

struct ClusterControlView: View {
    let session: ClusterSession
    @State private var confirmDisconnect = false
    @State private var copiedOrigin = false

    var body: some View {
        if let status = session.status {
            connection(status)
            if status.state != .connecting {
                Section(status.searching ? "Current search" : "Search totals") {
                    ClusterMetrics(rate: status.liveRate, tested: status.tested, matches: status.matches)
                    if status.waiting {
                        Label("Enable this device or a helper to continue.", systemImage: "pause.circle")
                            .foregroundStyle(.orange)
                    }
                }
                Section {
                    Toggle("Scan on this device", isOn: Binding(get: { status.local }, set: { session.setLocal($0) }))
                    ClusterMetrics(rate: status.localRate, tested: status.localTested, matches: status.localMatches)
                } footer: {
                    if !status.searching {
                        Text("Local scans use the worker count and GPU setting in search settings.")
                    }
                }
                helpersSection(status)
                ForEach(status.peers) { peer in
                    ClusterPeerSection(session: session, peer: peer)
                }
            }
        } else {
            setup
        }
    }

    @ViewBuilder private var setup: some View {
        Section {
            Text("Host a cluster on this device so other Seed Seeker apps or CLI workers on your LAN or tailnet can discover it and help.")
                .fixedSize(horizontal: false, vertical: true)
            LabeledContent("Bind IPv4") {
                TextField("0.0.0.0", text: Binding(
                    get: { session.hostAddress },
                    set: { session.hostAddress = $0 }
                ))
                .labelsHidden()
                .multilineTextAlignment(.trailing)
                .font(.callout.monospaced())
                .autocorrectionDisabled()
                #if os(iOS)
                .textInputAutocapitalization(.never)
                .keyboardType(.numbersAndPunctuation)
                #endif
            }
            LabeledContent("Port") {
                TextField("46003", text: Binding(
                    get: { session.hostPortText },
                    set: { session.hostPortText = $0 }
                ))
                .labelsHidden()
                .multilineTextAlignment(.trailing)
                .font(.callout.monospaced())
                .autocorrectionDisabled()
                #if os(iOS)
                .keyboardType(.numberPad)
                #endif
            }
            if !session.validHostPort && !session.hostPortText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                Text("Enter a port between 1 and 65535.")
                    .foregroundStyle(.orange)
            }
            if !session.errorIsExternal { warning }
            if session.hasFinders {
                Label("Stop all running searches before hosting or connecting.", systemImage: "info.circle")
                    .foregroundStyle(.secondary)
            }
            Button(action: { session.startHosting() }) {
                Label("Start hosting", systemImage: "antenna.radiowaves.left.and.right")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .disabled(!session.canStartHosting)
        } header: {
            Text("Host on this device")
        } footer: {
            Text("Use 0.0.0.0 (all LAN and tailnet interfaces) or enter a specific private IPv4 address. Only private-network helpers can connect.")
        }

        Section {
            Text("Connect to an external Seed Seeker host, such as a Bun web host or HTTPS proxy. Paste the controller link from its terminal.")
                .fixedSize(horizontal: false, vertical: true)
            ClusterLinkPaste(title: "Private controller link", action: { session.paste($0) })
            destination(hosting: false)
            if session.errorIsExternal { warning }
            Button(action: { session.connect() }) {
                Label("Connect as controller", systemImage: "network")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.bordered)
            .disabled(!session.canConnect)
        } header: {
            Text("Or connect to an external host")
        } footer: {
            Text("Check the host before connecting. This replaces any other controller. Keep the controller link private.")
        }
    }

    private func helpersSection(_ status: ClusterControllerStatus) -> some View {
        Section {
            if status.hosting {
                Text("Helpers on your LAN or tailnet discover this host automatically, or can connect using the address below.")
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                Text("Helpers on your LAN or tailnet can connect to this host using the address below.")
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let origin = session.origin {
                HStack {
                    Text(verbatim: origin)
                        .font(.callout.monospaced())
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer()
                    Button(action: { copyOrigin(origin) }) {
                        Label(copiedOrigin ? "Copied" : "Copy address",
                              systemImage: copiedOrigin ? "checkmark" : "doc.on.doc")
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
            }
        } header: {
            Text("Helpers (\(status.peers.count))")
        } footer: {
            if status.peers.isEmpty {
                Text("Helpers receive the search query and send matching seeds back. Only host on trusted private networks.")
            }
        }
        .task(id: copiedOrigin) {
            guard copiedOrigin else { return }
            do { try await Task.sleep(for: .seconds(2)) } catch { return }
            copiedOrigin = false
        }
    }

    private func copyOrigin(_ origin: String) {
        #if os(iOS)
        UIPasteboard.general.string = origin
        #else
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(origin, forType: .string)
        #endif
        copiedOrigin = true
    }

    @ViewBuilder private func destination(hosting: Bool) -> some View {
        if let origin = session.origin {
            LabeledContent(hosting ? "Hosting on" : "Host") {
                Text(verbatim: origin)
                    .font(.callout.monospaced())
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    @ViewBuilder private var warning: some View {
        if let error = session.error {
            Label(error, systemImage: "exclamationmark.triangle")
                .foregroundStyle(.orange)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func connection(_ status: ClusterControllerStatus) -> some View {
        let stopLabel = status.hosting ? "Stop hosting" : "Disconnect"
        let confirmTitle = status.hosting
            ? "Stop hosting and cancel the distributed search?"
            : "Disconnect and cancel the distributed search?"
        let confirmAction = status.hosting ? "Stop hosting and cancel search" : "Disconnect and cancel search"
        return Section {
            HStack {
                if !session.online {
                    ProgressView().controlSize(.small)
                }
                Label(status.title, systemImage: status.hosting ? "antenna.radiowaves.left.and.right" : "network")
                    .font(.headline)
                    .foregroundStyle(session.online ? Color.accentColor : .secondary)
                Spacer()
                Button(stopLabel, role: .destructive) {
                    session.refresh()
                    if session.controlsSearch { confirmDisconnect = true }
                    else { session.disconnect() }
                }
                .buttonStyle(.bordered)
                .confirmationDialog(confirmTitle, isPresented: $confirmDisconnect, titleVisibility: .visible) {
                    Button(confirmAction, role: .destructive, action: { session.disconnect() })
                }
            }
            destination(hosting: status.hosting)
            warning
        } header: {
            Text(status.hosting ? "Hosting" : "Controller")
        } footer: {
            #if os(iOS)
            if status.searching {
                Text(status.hosting
                     ? "Leaving the app stops hosting and cancels this search."
                     : "Leaving the app disconnects and cancels this search.")
            } else {
                Text(status.hosting
                     ? "Close this sheet and search in Finder. Local scans use your search worker and GPU settings. Leaving the app stops hosting."
                     : "Close this sheet and search in Finder. Local scans use your search worker and GPU settings. Leaving the app disconnects the controller.")
            }
            #else
            if !status.searching {
                Text("You can close this window and start a search in the main window. Local scans use your search worker and GPU settings.")
            }
            #endif
        }
    }
}
