// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

public struct EnvironmentsView: View {
    package static let initialSize = CGSize(width: 500, height: 224)
    private let session: ClusterSession
    @Environment(\.scenePhase) private var phase
    @State private var advanced: Bool

    public init(session: ClusterSession) {
        self.session = session
        _advanced = State(initialValue: !session.validHostPort)
    }

    private var minimumHeight: CGFloat {
        if session.guild.isActive { return session.guild.schedule.enabled ? 428 : 288 }
        if session.helper.status != nil { return 288 }
        if let status = session.status { return status.peers.isEmpty ? 330 : 452 }
        if session.role == .help { return 432 }
        if session.origin != nil { return 365 }
        if !session.validHostPort { return 300 }
        return advanced ? 268 : Self.initialSize.height
    }

    public var body: some View {
        VStack(spacing: 0) {
            if session.canChangeRole {
                Picker("Role", selection: Binding(get: { session.role }, set: { value in session.select(value) })) {
                    Text("Control").tag(ClusterSession.Role.control)
                    Text("Help").tag(ClusterSession.Role.help)
                }
                .labelsHidden().pickerStyle(.segmented).frame(width: 212)
                .navigationGroup()
                .padding(.vertical, 8)
                .background {
                    Button("Control") { session.select(.control) }.keyboardShortcut("1").hidden()
                    Button("Help") { session.select(.help) }.keyboardShortcut("2").hidden()
                }
                Divider()
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    if let status = session.guild.status {
                        MacGuildLive(guild: session.guild, status: status)
                    } else if let status = session.status {
                        MacController(session: session, status: status)
                    } else if let status = session.helper.status {
                        MacHelping(helper: session.helper, status: status)
                    } else if session.role == .help {
                        MacDiscovery(session: session)
                    } else {
                        controlSetup
                    }
                }
                .padding(16).frame(maxWidth: 800, alignment: .leading).frame(maxWidth: .infinity)
            }
            if session.status != nil || session.helper.status != nil || session.guild.isActive {
                Divider()
                Text("The session continues when you close this window.")
                    .font(.callout).foregroundStyle(.secondary).padding(8)
            }
        }
        .frame(minWidth: 400, minHeight: minimumHeight)
        .background(Color.inspector).tint(Color.seedAccent)
        .onAppear { session.openPanel() }
        .onDisappear { session.closePanel() }
        .onChange(of: phase) { _, phase in
            if phase != .active && session.origin != nil { session.discardControllerLink() }
        }
    }

    @ViewBuilder private var controlSetup: some View {
        if session.hasFinders { NetworkNotice("Stop running searches before connecting.") }
        HStack(spacing: 10) {
            Image(systemName: "desktopcomputer").frame(width: 22).font(.title3).foregroundStyle(.secondary)
            VStack(alignment: .leading, spacing: 3) {
                Text("This Mac").font(.body.weight(.medium))
                Text("Share on a trusted LAN or tailnet.").font(.callout).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
            Button("Start Hosting") { session.startHosting() }
                .primaryActionStyle()
                .disabled(!session.canStartHosting).fixedSize()
                .help("Other devices can find this Mac in Help. Connected helpers receive the search query.")
        }
        DisclosureGroup(isExpanded: $advanced) {
            hostSettings.padding(.top, 7)
        } label: {
            HStack {
                Text("Address and port")
                Spacer()
                if !advanced {
                    Text(bindSummary).monospacedDigit().foregroundStyle(.secondary)
                        .lineLimit(1).truncationMode(.middle)
                }
            }
        }.padding(.leading, 31)
        if !session.validHostPort { NetworkNotice("Choose a port from 1 to 65535.") }
        if let error = session.error, !session.errorIsExternal { NetworkNotice(error) }
        Divider()
        HStack(spacing: 10) {
            Image(systemName: "server.rack").frame(width: 22).font(.title3).foregroundStyle(.secondary)
            VStack(alignment: .leading, spacing: 3) {
                Text("External controller").font(.body.weight(.medium))
                Text("Use the private link from your host.").font(.callout).foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
            PasteButton(payloadType: String.self) { session.paste($0.first ?? "") }
                .accessibilityLabel("Paste private controller link")
        }
        if let origin = session.origin {
            VStack(alignment: .leading, spacing: 8) {
                HostPreview(origin: origin)
                Text("Connecting replaces the host’s current controller.").font(.callout)
                HStack {
                    Button("Connect") { session.connect() }
                        .disabled(!session.canConnect).primaryActionStyle()
                    Button("Discard", action: session.discardControllerLink)
                }
            }.padding(.leading, 32)
        }
        if session.errorIsExternal, let error = session.error { NetworkNotice(error) }
    }

    private var bindSummary: String {
        let bind = session.hostAddress.trimmingCharacters(in: .whitespacesAndNewlines)
        return "\(bind.isEmpty || bind == "0.0.0.0" ? "All interfaces" : bind) · \(session.hostPortText)"
    }

    private var hostSettings: some View {
        @Bindable var session = session
        return HStack {
            TextField("IPv4", text: $session.hostAddress, prompt: Text("0.0.0.0"))
                .help("Use 0.0.0.0 for all private interfaces or specify a private IPv4 address.")
            TextField("Port", text: $session.hostPortText, prompt: Text("46003")).frame(width: 95)
            Button("Reset") {
                session.hostAddress = "0.0.0.0"
                session.hostPortText = "46003"
            }
        }.textFieldStyle(.roundedBorder).autocorrectionDisabled()
    }
}

struct NetworkHeading: View {
    let title: String
    let icon: String
    init(_ title: String, _ icon: String) { self.title = title; self.icon = icon }
    var body: some View {
        Label(title, systemImage: icon).font(.body.weight(.medium)).accessibilityAddTraits(.isHeader)
    }
}

struct NetworkNotice: View {
    let message: String
    init(_ message: String) { self.message = message }
    var body: some View {
        Label(message, systemImage: "exclamationmark.triangle.fill")
            .foregroundStyle(Color.seedAccent).font(.callout)
            .fixedSize(horizontal: false, vertical: true)
    }
}

struct HostPreview: View {
    let origin: String

    var body: some View {
        Label {
            Text(verbatim: origin).font(.callout).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: origin.hasPrefix("https://") ? "lock" : "network")
        }
        if origin.hasPrefix("http://") {
            NetworkNotice("Unencrypted HTTP. Only connect on trusted networks. The host sees your IP address.")
        } else if origin != CommunityLobby.defaultOrigin {
            NetworkNotice("Third-party host. Only connect if you trust it. The host sees your IP address.")
        }
    }
}
#endif
