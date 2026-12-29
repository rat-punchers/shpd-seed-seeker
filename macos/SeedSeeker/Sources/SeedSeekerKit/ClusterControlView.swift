// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

struct ClusterControlView: View {
    let session: ClusterSession
    @State private var confirmDisconnect = false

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
                    Toggle("Scan on this device", isOn: Binding(get: { status.local }, set: session.setLocal))
                    ClusterMetrics(rate: status.localRate, tested: status.localTested, matches: status.localMatches)
                } footer: {
                    if !status.searching {
                        Text("Local scans use the CPU worker count in search settings.")
                    }
                }
                ClusterInvitationView(session: session, count: status.peers.count)
                ForEach(status.peers) { peer in
                    ClusterPeerSection(session: session, peer: peer)
                }
            }
        } else {
            setup
        }
    }

    private var setup: some View {
        Section {
            Text("Start a private Seed Seeker host. Paste the controller link from its terminal to run searches across your devices.")
                .fixedSize(horizontal: false, vertical: true)
            ClusterLinkPaste(title: "Private controller link", action: session.paste)
            destination
            warning
            if session.hasFinders {
                Label("Stop all running searches before connecting.", systemImage: "info.circle")
                    .foregroundStyle(.secondary)
            }
            Button(action: session.connect) {
                Label("Connect as controller", systemImage: "network")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .disabled(!session.canConnect)
        } footer: {
            Text("Check the host before connecting. This replaces any other controller. Keep the controller link private and invite only trusted helpers.")
        }
    }

    @ViewBuilder private var destination: some View {
        if let origin = session.origin {
            LabeledContent("Host") {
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
        Section {
            HStack {
                if !session.online {
                    ProgressView().controlSize(.small)
                }
                Label(status.title, systemImage: "network")
                    .font(.headline)
                    .foregroundStyle(session.online ? Color.accentColor : .secondary)
                Spacer()
                Button("Disconnect", role: .destructive) {
                    session.refresh()
                    if session.controlsSearch { confirmDisconnect = true }
                    else { session.disconnect() }
                }
                .buttonStyle(.bordered)
                .confirmationDialog("Disconnect and cancel the distributed search?",
                                    isPresented: $confirmDisconnect, titleVisibility: .visible) {
                    Button("Disconnect and cancel search", role: .destructive, action: session.disconnect)
                }
            }
            destination
            warning
        } header: {
            Text("Controller")
        } footer: {
            #if os(iOS)
            if status.searching {
                Text("Leaving the app disconnects and cancels this search.")
            } else {
                Text("Close this sheet and search in Finder. New searches use CPU workers. Leaving the app disconnects the controller.")
            }
            #else
            if !status.searching {
                Text("You can close this window and start a search in the main window. New searches use CPU workers.")
            }
            #endif
        }
    }
}

private struct ClusterInvitationView: View {
    let session: ClusterSession
    let count: Int
    @State private var copied: Bool?

    var body: some View {
        Section {
            if let invite = session.invitation {
                LabeledContent("Link expires in") {
                    Text(invite.expiration, style: .timer)
                        .monospacedDigit()
                        .accessibilityLabel("Time until link expires")
                }
                #if os(macOS)
                HStack {
                    copyButton
                    Spacer()
                    revokeButton
                }
                #else
                copyButton
                revokeButton
                #endif
                if copied == false {
                    Text("Couldn’t copy the link. Try again.").foregroundStyle(.orange)
                }
            } else if session.requestingInvite {
                HStack {
                    ProgressView().controlSize(.small)
                    Text("Requesting link…")
                }
            } else {
                Button("Invite helper", systemImage: "person.badge.plus", action: session.invite)
                    .disabled(!session.online || count >= 16)
            }
        } header: {
            Text("Helpers (\(count) of 16)")
        } footer: {
            if count >= 16 {
                Text("Forget a helper to make room for another device.")
            } else if count == 0 || session.invitation != nil {
                Text("Each link works once and expires after five minutes. Helpers receive the search query and send matches back.")
            }
        }
        .onChange(of: session.invitation?.expiresAt) { copied = nil }
        .task(id: copied) {
            guard copied == true else { return }
            do { try await Task.sleep(for: .seconds(2)) } catch { return }
            copied = nil
        }
    }

    private var copyButton: some View {
        Button(action: { copied = session.copyInvitation(to: copy) }) {
            Label(copied == true ? "Copied" : "Copy helper link",
                  systemImage: copied == true ? "checkmark" : "doc.on.doc")
        }
    }

    private var revokeButton: some View {
        Button("Revoke link", role: .destructive, action: session.revoke)
    }

    private func copy(_ link: String, expiration: Date) -> Bool {
        #if os(iOS)
        UIPasteboard.general.setItems([["public.utf8-plain-text": link]], options: [.expirationDate: expiration])
        return true
        #else
        let item = NSPasteboardItem()
        item.setString(link, forType: .string)
        item.setData(Data(), forType: .init("org.nspasteboard.ConcealedType"))
        NSPasteboard.general.clearContents()
        return NSPasteboard.general.writeObjects([item])
        #endif
    }
}
