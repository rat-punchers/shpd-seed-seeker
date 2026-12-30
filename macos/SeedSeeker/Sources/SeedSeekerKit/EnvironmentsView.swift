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
        } else {
            pairing
        }
        Section {
            if let error = helper.error {
                Label(error, systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if helper.status == nil {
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
            } else {
                Button(role: .destructive, action: helper.stop) {
                    Label("Stop helping", systemImage: "stop.fill")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
            }
        } footer: {
            #if os(iOS)
            Text("The screen stays awake while you help. Closing this screen or switching apps stops the helper. Searching uses battery power.")
            #else
            Text("Keep this window open while helping. Closing it stops the helper. More workers use more power.")
            #endif
        }
    }

    @ViewBuilder private var pairing: some View {
        @Bindable var helper = helper
        Section {
            Text("Ask the controller for a one-time helper link. Copy the original link and paste it here before opening it.")
                .fixedSize(horizontal: false, vertical: true)
            ClusterLinkPaste(title: "Private helper link", action: helper.paste)
            host
        } footer: {
            Text("Only join a host you trust on a private network. It can run seed searches on this device and receive matches.")
        }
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
        }
    }

    @ViewBuilder private var host: some View {
        if let address = helper.host {
            LabeledContent("Host") { Text(verbatim: address) }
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
