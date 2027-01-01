// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
import SwiftUI

/// iOS asks before starting network discovery. Reading controller state alone
/// must not start a LAN scan just because the last role was Help.
public struct iOSEnvironmentsView: View {
    private let session: ClusterSession
    @Environment(\.scenePhase) private var scenePhase
    @State private var selection = 0

    public init(session: ClusterSession) { self.session = session }

    public var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                if session.canChangeRole {
                    Picker("Role", selection: Binding(
                        get: { session.role },
                        set: { role in
                            guard role != session.role else { return }
                            session.select(role)
                            selection += 1
                        }
                    )) {
                        Text("Control").tag(ClusterSession.Role.control)
                        Text("Help").tag(ClusterSession.Role.help)
                    }
                    .pickerStyle(.segmented)
                    .padding(.horizontal, 18).padding(.top, 8)
                    .sensoryFeedback(.selection, trigger: selection)
                }
                if let status = session.guild.status {
                    iOSGuildDashboard(guild: session.guild, status: status)
                } else if let status = session.helper.status {
                    HelpingDashboard(helper: session.helper, status: status)
                } else if let status = session.status {
                    ControllerDashboard(session: session, status: status)
                } else if session.role == .help {
                    HelperSetup(session: session)
                        .padding(.horizontal, 18)
                } else {
                    ControllerSetup(session: session)
                        .padding(.horizontal, 18)
                }
            }
            .frame(maxWidth: 960)
            .padding(.bottom, 32)
            .frame(maxWidth: .infinity)
        }
        .background(IOSDesign.background)
        .scrollDismissesKeyboard(.interactively)
        .onAppear { session.refresh() }
        .onDisappear { session.closePanel() }
        .onChange(of: scenePhase) { _, phase in
            if phase == .active { session.refresh() }
        }
    }

}

struct ControllerSetup: View {
    @Bindable var session: ClusterSession
    @State private var privateLink: ClusterLink?
    @State private var showAddress = false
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
                    NetworkHeading("Host on this device")
                    Text(session.bindsToLoopback ? "Only this device can connect. Choose a LAN or tailnet address to invite helpers."
                         : "Share a search on a trusted LAN or tailnet.")
                        .font(.subheadline).foregroundStyle(.secondary)
                    Divider()
                    DisclosureGroup(isExpanded: $showAddress) {
                        let layout = type.isAccessibilitySize ? AnyLayout(VStackLayout()) : AnyLayout(HStackLayout(spacing: 10))
                        layout {
                            input("Bind IPv4", hint: "0.0.0.0", text: $session.hostAddress, port: false)
                            input("Port", hint: "46003", text: $session.hostPortText, port: true)
                                .frame(maxWidth: type.isAccessibilitySize ? .infinity : 114)
                        }.padding(.vertical, 6)
                        NetworkNote("0.0.0.0 listens on all private interfaces.", "lock.shield")
                    } label: {
                        LabeledContent("Address and port", value: hostSummary)
                            .font(.subheadline).frame(minHeight: 34)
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
                }
            } right: {
                NetworkPanel {
                    HStack {
                        NetworkHeading("External controller")
                        Spacer()
                        PasteButton(payloadType: String.self) { strings in
                            editing = false
                            privateLink = ClusterLink(strings.first ?? "", kind: .host)
                            invalid = privateLink == nil
                        }
                        .buttonStyle(.bordered)
                        .buttonBorderShape(.capsule)
                        .accessibilityLabel("Paste private controller link")
                    }
                    if invalid {
                        NetworkNote("Paste a valid private controller link from the host terminal.", warning: true)
                    } else if let privateLink {
                        Text(verbatim: privateLink.origin).font(.callout.monospacedDigit()).privacySensitive()
                        NetworkNote("Check this host carefully. Connecting replaces its current controller.", warning: true)
                        NetworkAction("Connect as controller", "network") {
                            guard session.canChangeRole, !session.hasFinders, phase == .active else { return }
                            session.paste(privateLink.value)
                            clear()
                            session.connect()
                        }.disabled(session.hasFinders)
                        Button("Remove link", role: .cancel, action: clear).frame(maxWidth: .infinity, minHeight: 44)
                    }
                    if session.errorIsExternal, let error = session.error { NetworkNote(error, warning: true) }
                    Text("Use the private controller link from your host. Only its address will appear here.")
                        .font(.subheadline).foregroundStyle(.secondary)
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

    private var hostSummary: String {
        let address = session.hostAddress
        let label = address == "0.0.0.0" ? "All interfaces" : address
        return "\(label) · \(session.hostPortText)"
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
