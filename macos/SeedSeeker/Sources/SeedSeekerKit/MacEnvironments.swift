// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

public struct EnvironmentsView: View {
    private let session: ClusterSession
    @Environment(\.scenePhase) private var phase
    @State private var advanced = false

    public init(session: ClusterSession) { self.session = session }

    public var body: some View {
        VStack(spacing: 0) {
            HStack {
                if session.canChangeRole {
                    role(.control, "Control", "antenna.radiowaves.left.and.right", "1")
                    role(.help, "Help", "cpu", "2")
                } else {
                    Label(session.role == .control ? "Controller" : "Helping",
                          systemImage: session.role == .control ? "network" : "cpu")
                        .font(.headline).foregroundStyle(Color.iris)
                }
                Spacer()
                if session.status != nil || session.helper.status != nil {
                    Label("Session in progress", systemImage: "waveform.path.ecg").foregroundStyle(Color.shatteredMint)
                } else {
                    Label("This Mac", systemImage: "desktopcomputer").foregroundStyle(.secondary)
                }
            }
            .padding(.horizontal, 20).frame(height: 58)
            Divider()
            NetworkPage { wide in
                if let status = session.status {
                    MacController(session: session, status: status, wide: wide)
                } else if let status = session.helper.status {
                    MacHelping(helper: session.helper, status: status)
                } else if session.role == .help {
                    MacDiscovery(session: session, wide: wide)
                } else {
                    controlSetup(wide)
                }
            }
            if session.status != nil || session.helper.status != nil {
                Divider()
                Label("Closing this window keeps your session running.", systemImage: "macwindow")
                    .font(.callout).foregroundStyle(.secondary).padding(12)
            } else {
                Divider()
                HStack {
                    Label("⌘1  Control", systemImage: "keyboard")
                    Text("⌘2  Help")
                    if session.role == .help { Text("⌘R  Refresh") }
                    Spacer()
                }.font(.callout).foregroundStyle(.secondary).padding(.horizontal, 22).frame(height: 36)
            }
        }
        .background(Color.workspace)
        .tint(Color.iris)
        .onAppear { session.openPanel() }
        .onDisappear { session.closePanel() }
        .onChange(of: phase) { _, phase in
            if phase != .active && session.origin != nil { session.discardControllerLink() }
        }
    }

    private func role(_ role: ClusterSession.Role, _ title: String, _ icon: String, _ key: KeyEquivalent) -> some View {
        let selected = session.role == role
        return Button { session.select(role) } label: {
            Label(title, systemImage: icon)
                .font(.body.weight(.semibold))
                .padding(.horizontal, 14).frame(height: 31)
                .foregroundStyle(selected ? Color.white : Color.secondary)
                .background(selected ? Color.action : Color.clear, in: Capsule())
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .keyboardShortcut(key)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .help("\(title)  ⌘\(role == .control ? "1" : "2")")
    }

    @ViewBuilder private func controlSetup(_ wide: Bool) -> some View {
        NetworkBanner(title: "Search together",
                      subtitle: "Run a search on this Mac and let other devices on your private network share the work.")
        if session.hasFinders { NetworkNotice("Stop all running searches before hosting or connecting.") }
        NetworkCard {
            NetworkHeading("Host on this Mac", "antenna.radiowaves.left.and.right")
            HStack(spacing: 18) {
                Text("Start hosting, then open Help on your other devices. They can find this Mac on your LAN or tailnet.")
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                if wide { start }
            }
            if !wide { start }
            Label("Helpers receive your search query. Only host on a trusted private network.", systemImage: "lock.shield")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if let error = session.error, !session.errorIsExternal { NetworkNotice(error) }
            Divider()
            DisclosureGroup(isExpanded: $advanced) {
                hostSettings.padding(.top, 8)
            } label: {
                HStack {
                    Text("Network settings").fontWeight(.medium)
                    Spacer()
                    if !advanced {
                        Text(bindSummary).font(.caption.monospaced()).foregroundStyle(.secondary)
                            .lineLimit(1).truncationMode(.middle)
                    }
                }
            }
        }
        NetworkCard {
            HStack {
                NetworkHeading("External controller", "server.rack")
                Spacer()
                PasteButton(payloadType: String.self) { session.paste($0.first ?? "") }
                    .accessibilityLabel("Paste private controller link")
            }
            if let origin = session.origin {
                HostPreview(origin: origin)
                Text("Connecting replaces the current controller on that host. Keep your controller link private.")
                HStack {
                    Button("Connect as controller") { session.connect() }
                        .disabled(!session.canConnect).buttonStyle(.borderedProminent).tint(Color.action)
                    Button("Discard", action: session.discardControllerLink)
                }
            } else {
                Text("Already running a host or HTTPS proxy? Paste the private controller link from its terminal to review the destination.")
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            if session.errorIsExternal, let error = session.error { NetworkNotice(error) }
        }
    }

    private var bindSummary: String {
        let bind = session.hostAddress.trimmingCharacters(in: .whitespacesAndNewlines)
        return "\(bind.isEmpty || bind == "0.0.0.0" ? "All interfaces" : bind) · \(session.hostPortText)"
    }

    private var start: some View {
        Button("Start hosting", systemImage: "play.fill") { session.startHosting() }
            .buttonStyle(.borderedProminent).tint(Color.action).controlSize(.large)
            .disabled(!session.canStartHosting).fixedSize()
    }

    private var hostSettings: some View {
        @Bindable var session = session
        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                TextField("Bind IPv4", text: $session.hostAddress, prompt: Text("0.0.0.0"))
                TextField("Port", text: $session.hostPortText, prompt: Text("46003")).frame(width: 113)
                Button("Reset") {
                    session.hostAddress = "0.0.0.0"
                    session.hostPortText = "46003"
                }
            }
            .textFieldStyle(.roundedBorder).autocorrectionDisabled()
            if !session.validHostPort { NetworkNotice("Use a port from 1 to 65535.") }
            Text("Use 0.0.0.0 for all interfaces, or specify a private IPv4 address. Only private-network helpers can connect.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

struct NetworkPage<Content: View>: View {
    @ViewBuilder let content: (Bool) -> Content

    var body: some View {
        GeometryReader { frame in
            let wide = frame.size.width >= 735
            ScrollView {
                VStack(alignment: .leading, spacing: 16) { content(wide) }
                    .frame(maxWidth: 1080, alignment: .leading)
                    .padding(wide ? 24 : 16)
                    .frame(maxWidth: .infinity)
            }
        }
        .background(Color.inspector)
    }
}

struct NetworkCard<Content: View>: View {
    @ViewBuilder let content: () -> Content
    var body: some View {
        VStack(alignment: .leading, spacing: 12) { content() }
            .frame(maxWidth: .infinity, alignment: .leading).padding(18).insetPanel(radius: 14)
    }
}

struct NetworkHeading: View {
    let title: String
    let icon: String
    init(_ title: String, _ icon: String) { self.title = title; self.icon = icon }
    var body: some View {
        HStack(spacing: 9) {
            Image(systemName: icon).font(.system(size: 16, weight: .semibold))
                .foregroundStyle(Color.iris).frame(width: 30, height: 30)
                .background(Color.iris.opacity(0.12), in: RoundedRectangle(cornerRadius: 8))
            Text(title).font(.system(size: 16, weight: .semibold))
        }
        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
    }
}

struct NetworkNotice: View {
    let message: String
    init(_ message: String) { self.message = message }
    var body: some View {
        Label(message, systemImage: "exclamationmark.triangle.fill")
            .foregroundStyle(Color.shatteredYellow)
            .fixedSize(horizontal: false, vertical: true)
            .padding(10).frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.orange.opacity(0.11), in: RoundedRectangle(cornerRadius: 8))
    }
}

struct HostPreview: View {
    let origin: String

    var body: some View {
        Label {
            Text(verbatim: origin).font(.callout.monospaced()).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: origin.hasPrefix("https://") ? "lock" : "network")
        }
        if origin.hasPrefix("http://") {
            NetworkNotice("Unencrypted HTTP. Only connect on a trusted private network. The host will see your IP address.")
        } else if origin != CommunityLobby.defaultOrigin {
            NetworkNotice("Third-party host. Only connect if you trust this host. It will see your IP address.")
        }
    }
}
#endif
