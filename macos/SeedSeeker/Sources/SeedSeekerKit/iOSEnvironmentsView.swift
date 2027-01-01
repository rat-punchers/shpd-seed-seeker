// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
import SwiftUI

/// iOS asks before starting network discovery. Reading controller state alone
/// must not start a LAN scan just because the last role was Help.
public struct iOSEnvironmentsView: View {
    private let session: ClusterSession
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var selection = 0

    public init(session: ClusterSession) { self.session = session }

    public var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                if session.canChangeRole {
                    HStack(spacing: 4) {
                        role("Control", symbol: "antenna.radiowaves.left.and.right", role: .control)
                        role("Help", symbol: "hand.raised.fill", role: .help)
                    }
                    .padding(4).background(NetworkInk.panel, in: .capsule)
                    .padding(.horizontal, 18).padding(.top, 8)
                    .sensoryFeedback(.selection, trigger: selection)
                }
                if let status = session.helper.status {
                    HelpingDashboard(helper: session.helper, status: status)
                } else if let status = session.status {
                    ControllerDashboard(session: session, status: status)
                } else if session.role == .help {
                    NetworkBanner(art: "Lighthouse", title: "Join a search", caption: "Share your CPU with a host", color: NetworkInk.mint)
                    HelperSetup(session: session)
                        .padding(.horizontal, 18)
                } else {
                    NetworkBanner(art: "SignalFire", title: "Lead a search", caption: "Bring your devices together")
                    ControllerSetup(session: session)
                        .padding(.horizontal, 18)
                }
            }
            .frame(maxWidth: 960)
            .padding(.bottom, 32)
            .frame(maxWidth: .infinity)
        }
        .background(NetworkInk.night)
        .scrollDismissesKeyboard(.interactively)
        .onAppear { session.refresh() }
        .onDisappear { session.closePanel() }
        .onChange(of: scenePhase) { _, phase in
            if phase == .active { session.refresh() }
        }
    }

    private func role(_ title: String, symbol: String, role: ClusterSession.Role) -> some View {
        let active = session.role == role
        return Button {
            guard !active else { return }
            withAnimation(reduceMotion ? nil : .snappy) {
                session.select(role)
                selection += 1
            }
        } label: {
            Label(title, systemImage: symbol).font(.headline)
                .foregroundStyle(active ? (role == .control ? NetworkInk.gold : NetworkInk.mint) : Color.secondary)
                .padding(.vertical, 8)
                .frame(maxWidth: .infinity, minHeight: 46)
                .background(active ? NetworkInk.inset : Color.clear, in: .capsule)
                .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(active ? .isSelected : [])
    }
}

struct ControllerSetup: View {
    @Bindable var session: ClusterSession
    @State private var privateLink: ClusterLink?
    @State private var invalid = false
    @Environment(\.scenePhase) private var phase
    @Environment(\.dynamicTypeSize) private var type
    @FocusState private var editing: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            if session.hasFinders {
                NetworkNote("Stop your search in Finder before hosting or connecting.", warning: true)
            }
            NetworkColumns {
                NetworkPanel {
                    NetworkHeading("Host on this device", "antenna.radiowaves.left.and.right")
                    Text("Helpers on your LAN or tailnet can find this device and search alongside you.")
                        .font(.subheadline).foregroundStyle(.secondary)
                    let layout = type.isAccessibilitySize ? AnyLayout(VStackLayout()) : AnyLayout(HStackLayout(spacing: 10))
                    layout {
                        input("Bind IPv4", hint: "0.0.0.0", text: $session.hostAddress, port: false)
                        input("Port", hint: "46003", text: $session.hostPortText, port: true)
                            .frame(maxWidth: type.isAccessibilitySize ? .infinity : 114)
                    }
                    if !session.validHostPort {
                        NetworkNote("Use a port between 1 and 65535.", warning: true)
                    }
                    if !session.errorIsExternal, let error = session.error { NetworkNote(error, warning: true) }
                    NetworkAction("Start hosting", "play.fill") {
                        editing = false
                        clear()
                        session.startHosting()
                    }.disabled(!session.canStartHosting)
                    NetworkNote("0.0.0.0 listens on all private interfaces. Only host on networks you trust.", "lock.shield")
                }
            } right: {
                NetworkPanel {
                    NetworkHeading("External host", "network", NetworkInk.lilac)
                    Text("Use the private controller link printed by your web host or HTTPS proxy.")
                        .font(.subheadline).foregroundStyle(.secondary)
                    HStack {
                        Label("Controller link", systemImage: "key.fill").font(.subheadline.weight(.medium))
                        Spacer()
                        PasteButton(payloadType: String.self) { strings in
                            editing = false
                            privateLink = ClusterLink(strings.first ?? "", kind: .host)
                            invalid = privateLink == nil
                        }
                        .buttonStyle(.bordered)
                        .accessibilityLabel("Paste private controller link")
                    }
                    if invalid {
                        NetworkNote("Paste a valid private controller link from the host terminal.", warning: true)
                    } else if let privateLink {
                        Text(verbatim: privateLink.origin).font(.callout.monospaced()).privacySensitive()
                        NetworkNote("Check this host carefully. Connecting replaces its current controller.", warning: true)
                        NetworkAction("Connect as controller", "network", color: NetworkInk.lilac) {
                            guard session.canChangeRole, !session.hasFinders, phase == .active else { return }
                            session.paste(privateLink.value)
                            clear()
                            session.connect()
                        }.disabled(session.hasFinders)
                        Button("Remove link", role: .cancel, action: clear).frame(maxWidth: .infinity, minHeight: 44)
                    }
                    if session.errorIsExternal, let error = session.error { NetworkNote(error, warning: true) }
                    NetworkNote("Keep this link private. Only the host address appears here.", "lock.fill")
                }
            }
        }
        .onDisappear(perform: clear)
        .onChange(of: phase) { _, value in if value != .active { clear() } }
        .toolbar {
            if editing {
                ToolbarItemGroup(placement: .keyboard) {
                    Spacer()
                    Button("Done") { editing = false }
                }
            }
        }
    }

    private func clear() {
        privateLink = nil
        invalid = false
    }

    private func input(_ title: String, hint: String, text: Binding<String>, port: Bool) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
            TextField(hint, text: text)
                .keyboardType(port ? .numberPad : .numbersAndPunctuation)
                .focused($editing)
                .networkField().accessibilityLabel(title)
        }
    }
}
#endif
