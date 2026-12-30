// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

/// Keep the system Paste button's accessibility frame on its tappable area.
/// LabeledContent can expand the frame across the whole row on iOS.
struct ClusterLinkPaste: View {
    let title: String
    let action: (String) -> Void

    var body: some View {
        HStack {
            Text(title)
            Spacer()
            PasteButton(payloadType: String.self) { values in
                action(values.first ?? "")
            }
            .fixedSize()
            .accessibilityLabel("Paste \(title.lowercased())")
        }
        .accessibilityElement(children: .contain)
    }
}

/// Shared by the macOS Environments window and the iOS Finder sheet.
public struct EnvironmentsView: View {
    private let session: ClusterSession
    private var helper: ClusterHelper { session.helper }
    #if os(iOS)
    @Environment(\.scenePhase) private var scenePhase
    @State private var previousIdleTimer: Bool?
    #endif

    public init(session: ClusterSession) {
        self.session = session
    }

    public var body: some View {
        Form {
            if session.canChangeRole {
                Section {
                    Picker("Role", selection: Binding(get: { session.role }, set: { session.select($0) })) {
                        Text("Control").tag(ClusterSession.Role.control)
                        Text("Help").tag(ClusterSession.Role.help)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .frame(maxWidth: .infinity)
                    .controlSize(.large)
                }
            }
            switch session.role {
            case .control:
                ClusterControlView(session: session)
            case .help:
                helperSections
            }
        }
        .formStyle(.grouped)
        .task(id: helper.status != nil) {
            while helper.status != nil {
                do { try await Task.sleep(for: .seconds(1)) } catch { return }
                helper.poll()
            }
        }
        .onAppear { session.openPanel() }
        .onDisappear {
            session.closePanel()
            #if os(iOS)
            keepAwake(false)
            #endif
        }
        #if os(iOS)
        .onChange(of: helper.status != nil && scenePhase == .active, initial: true) { _, awake in
            keepAwake(awake)
        }
        #endif
    }

    #if os(iOS)
    private func keepAwake(_ awake: Bool) {
        let app = UIApplication.shared
        if awake && previousIdleTimer == nil {
            previousIdleTimer = app.isIdleTimerDisabled
            app.isIdleTimerDisabled = true
        } else if !awake, let previousIdleTimer {
            app.isIdleTimerDisabled = previousIdleTimer
            self.previousIdleTimer = nil
        }
    }
    #endif

    @ViewBuilder private var helperSections: some View {
        if let status = helper.status {
            progress(status)
            Section {
                if let error = helper.error {
                    Label(error, systemImage: "exclamationmark.triangle")
                        .foregroundStyle(.orange)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Button(role: .destructive, action: helper.stop) {
                    Label("Stop helping", systemImage: "stop.fill")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
            } footer: {
                helperFooter
            }
        } else {
            nearbyControllers
            manualConnect
            deviceSettings
        }
    }

    @ViewBuilder private var nearbyControllers: some View {
        Section {
            if helper.discovered.isEmpty {
                if helper.discovering {
                    HStack(spacing: 8) {
                        ProgressView().controlSize(.small)
                        Text("Scanning LAN and tailnet for controllers…")
                            .foregroundStyle(.secondary)
                    }
                } else {
                    Text("No controllers found yet. Start hosting on another device, or enter its address below.")
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            } else {
                ForEach(helper.discovered) { discovered in
                    discoveredRow(discovered)
                }
            }
        } header: {
            HStack {
                Text("Nearby controllers")
                Spacer()
                if helper.discovering {
                    ProgressView().controlSize(.small)
                } else {
                    Button("Refresh", systemImage: "arrow.clockwise", action: helper.refreshDiscovery)
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                        .accessibilityLabel("Refresh nearby controllers")
                }
            }
            .textCase(nil)
        }
    }

    private func discoveredRow(_ discovered: ClusterDiscoveredHost) -> some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(verbatim: discovered.name)
                        .font(.headline)
                    Text(discovered.sourceLabel)
                        .font(.caption2.weight(.medium))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(.secondary.opacity(0.15), in: Capsule())
                }
                Text("\(discovered.origin) · \(discovered.peers) \(discovered.peers == 1 ? "helper" : "helpers")")
                    .font(.caption.monospaced())
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                if !discovered.compatible {
                    Text("Incompatible version")
                        .font(.caption)
                        .foregroundStyle(.orange)
                }
            }
            Spacer(minLength: 8)
            Button("Join") { helper.join(address: discovered.origin) }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
                .disabled(!discovered.compatible || !helper.canQuickJoin)
        }
        .padding(.vertical, 2)
    }

    @ViewBuilder private var manualConnect: some View {
        @Bindable var helper = helper
        Section {
            TextField("192.168.1.20:46003", text: $helper.address)
                .font(.callout.monospaced())
                .autocorrectionDisabled()
                #if os(iOS)
                .textInputAutocapitalization(.never)
                .keyboardType(.URL)
                #endif
                .onSubmit { helper.join() }
            if let error = helper.error {
                Label(error, systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if session.hasFinders {
                Label("Stop all running searches before helping.", systemImage: "info.circle")
                    .foregroundStyle(.secondary)
            }
            Button(action: helper.join) {
                Label("Join as a helper", systemImage: "network")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .disabled(!helper.canJoin)
        } header: {
            Text("Connect manually")
        } footer: {
            Text("Enter a host’s IPv4 address (with optional port) or HTTPS URL. Only join a host you trust on a private network.")
        }
    }

    @ViewBuilder private var deviceSettings: some View {
        @Bindable var helper = helper
        Section {
            LabeledContent("Device name") {
                TextField("Device name", text: $helper.name)
                    .labelsHidden()
                    .multilineTextAlignment(.trailing)
                    .autocorrectionDisabled()
            }
            if !helper.validName {
                Text("Enter a device name of 1–40 characters.")
                    .foregroundStyle(.orange)
            }
            Stepper(value: $helper.capacity, in: 1...helper.maxWorkers) {
                LabeledContent("Worker limit", value: "\(helper.capacity) of \(helper.maxWorkers)")
            }
        } footer: {
            helperFooter
        }
    }

    @ViewBuilder private var helperFooter: some View {
        #if os(iOS)
        Text("The screen stays awake while you help. Closing this screen or switching apps stops the helper. Searching uses battery power.")
        #else
        Text("Keep this window open while helping. Closing it stops the helper. More workers use more power.")
        #endif
    }

    @ViewBuilder private var host: some View {
        if let address = helper.host {
            LabeledContent("Host") { Text(verbatim: address).font(.callout.monospaced()) }
        }
    }

    @ViewBuilder private func progress(_ status: ClusterStatus) -> some View {
        Section {
            LabeledContent("Device name", value: status.name)
            host
            LabeledContent("Active workers", value: "\(status.active) of \(status.workers)")
            LabeledContent("Worker limit", value: status.capacity.formatted())
        } header: {
            Label(status.state.title, systemImage: "network")
                .font(.headline)
                .textCase(nil)
        }
        Section("This pairing") {
            let rate = status.rate.formatted(.number.precision(.fractionLength(0...1)))
            LabeledContent("Rate", value: "\(rate) seeds/s")
            LabeledContent("Tested", value: status.tested.formatted())
            LabeledContent("Matches", value: status.matches.formatted())
        }
        .monospacedDigit()
    }
}

private extension ClusterStatus.State {
    var title: String {
        switch self {
        case .idle: "Idle"
        case .connecting: "Connecting…"
        case .ready: "Ready for searches"
        case .searching: "Searching"
        case .disabled: "Disabled by controller"
        case .reconnecting: "Reconnecting…"
        case .error: "Disconnected"
        }
    }
}
