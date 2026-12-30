// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

/// Folding@home-style public community helping view shared by iOS and macOS.
public struct CommunityView: View {
    private let cluster: ClusterSession
    private let onOpenEnvironments: (() -> Void)?
    private let origin: String
    private var helper: ClusterHelper { cluster.helper }

    @Environment(\.scenePhase) private var scenePhase
    @State private var listings: [PublicSearchListing] = []
    @State private var loading = true
    @State private var refreshing = false
    @State private var loadError: String?
    @State private var refreshNonce = 0
    @State private var pendingLink: ClusterLink?
    @State private var shareLinkError: String?
    @State private var showingQrScanner = false

    public init(cluster: ClusterSession, onOpenEnvironments: (() -> Void)? = nil) {
        self.cluster = cluster
        self.onOpenEnvironments = onOpenEnvironments
        self.origin = CommunityLobby.resolvedOrigin()
    }

    private var defaultWorkers: Int {
        max(1, min(helper.maxWorkers, max(1, ProcessInfo.processInfo.activeProcessorCount / 2)))
    }
    private var selectedWorkers: Int {
        min(helper.maxWorkers, max(1, helper.communityWorkers ?? defaultWorkers))
    }
    private var workersBinding: Binding<Int> {
        Binding(
            get: { selectedWorkers },
            set: { value in
                let clamped = min(helper.maxWorkers, max(1, value))
                helper.communityWorkers = clamped
                helper.capacity = clamped
            }
        )
    }

    private var isHelping: Bool { helper.status != nil }
    private var blockedMessage: String? {
        if cluster.status != nil { return "Disconnect from your cluster controller in Environments before helping." }
        if cluster.hasFinders { return "Stop all running searches before helping." }
        return nil
    }
    private var canJoinNow: Bool {
        !isHelping && blockedMessage == nil && helper.validName && (1...helper.maxWorkers).contains(selectedWorkers)
    }

    public var body: some View {
        container
            .task(id: "\(isHelping)-\(refreshNonce)") {
                guard !isHelping else { return }
                while !Task.isCancelled && !isHelping {
                    await loadLobby()
                    do { try await Task.sleep(for: .seconds(15)) } catch { return }
                }
            }
            .onChange(of: scenePhase) { _, phase in if phase != .active { clearPendingLink() } }
            .onChange(of: isHelping) { _, helping in if helping { clearPendingLink() } }
            .onChange(of: cluster.status != nil) { _, active in if active { clearPendingLink() } }
            .onChange(of: helper.error) { _, error in if error != nil { clearPendingLink() } }
            .onDisappear { clearPendingLink() }
            .sheet(isPresented: $showingQrScanner) { CameraQrScannerSheet { acceptShareLink($0) } }
    }

    @ViewBuilder private var container: some View {
        #if os(macOS)
        formContent
            .frame(maxWidth: 760)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color(nsColor: .windowBackgroundColor))
        #else
        formContent
        #endif
    }

    private var formContent: some View {
        Form {
            if let status = helper.status { helpingSections(status) } else { browseSections }
            if let onOpenEnvironments {
                Section {
                    Button(action: onOpenEnvironments) { Label("Open Environments", systemImage: "network") }
                } footer: {
                    Text("Host a private cluster or connect as a controller in Environments.")
                }
            }
        }
        .formStyle(.grouped)
    }

    @ViewBuilder private var browseSections: some View {
        @Bindable var helper = helper
        Section("Community Search") {
            Text("Volunteer spare CPU cores — Folding@home style — to help other players hunt for rare Shattered Pixel Dungeon seeds. No account needed, and you can stop anytime.")
                .fixedSize(horizontal: false, vertical: true)
            if let blockedMessage { Label(blockedMessage, systemImage: "info.circle").foregroundStyle(.secondary) }
            if let error = helper.error { warningLabel(error) }
            if let recommended = listings.first {
                Button { join(listing: recommended) } label: {
                    Label("Auto-join: \(recommended.title)", systemImage: "person.3.fill")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .disabled(!canJoinNow)
            }
        }

        Section("This device") {
            LabeledContent("Device name") {
                TextField("Device name", text: $helper.name)
                    .labelsHidden().multilineTextAlignment(.trailing).autocorrectionDisabled()
            }
            if !helper.validName { Text("Enter a device name of 1–40 characters.").foregroundStyle(.orange) }
            Stepper(value: workersBinding, in: 1...helper.maxWorkers) {
                LabeledContent("CPU workers", value: "\(selectedWorkers) of \(helper.maxWorkers)")
            }
        }

        Section {
            if loading && listings.isEmpty {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text("Loading active searches…").foregroundStyle(.secondary)
                }
            } else if let loadError, listings.isEmpty {
                warningLabel(loadError)
            } else if listings.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text("No active public searches right now").font(.headline)
                    Text("Check back shortly, paste a share link below, or host your own hunt in Environments.")
                        .font(.caption).foregroundStyle(.secondary)
                }
                .padding(.vertical, 4)
            } else {
                if let loadError { warningLabel(loadError).font(.caption) }
                ForEach(listings) { listingRow($0) }
            }
        } header: {
            HStack {
                Text("Active public searches")
                Spacer()
                Button { refreshNonce += 1 } label: {
                    Label("Refresh", systemImage: "arrow.clockwise").font(.caption)
                }
                .buttonStyle(.borderless)
                .disabled(refreshing)
            }
        }

        Section {
            ClusterLinkPaste(title: "Share link", action: acceptShareLink)
            Button { showingQrScanner = true } label: {
                Label("Scan QR", systemImage: "qrcode.viewfinder")
            }
            .disabled(!canJoinNow)
            if let pending = pendingLink { pendingShareLinkPreview(pending) }
            if let shareLinkError { warningLabel(shareLinkError) }
        } header: { Text("Have a share link?") } footer: {
            Text("Only the host origin is shown before you confirm. Never connect to an untrusted host.")
        }
    }

    @ViewBuilder private func pendingShareLinkPreview(_ pending: ClusterLink) -> some View {
        let isHttp = pending.origin.hasPrefix("http://")
        let isThirdParty = pending.origin != CommunityLobby.defaultOrigin
        VStack(alignment: .leading, spacing: 8) {
            Text("Host · \(pending.origin)")
                .font(.callout.monospaced())
            if isHttp {
                warningLabel("Unencrypted HTTP host (not \(CommunityLobby.defaultOrigin)). Only connect on a private network you trust — connecting shares your IP address.")
                    .font(.caption)
            } else if isThirdParty {
                warningLabel("Third-party host (not \(CommunityLobby.defaultOrigin)). Only connect if you trust this host — connecting shares your IP address.")
                    .font(.caption)
            }
            HStack(spacing: 10) {
                Button("Connect") { connectPendingShareLink() }
                    .buttonStyle(.borderedProminent)
                    .disabled(!canJoinNow)
                Button("Cancel", role: .cancel) { clearPendingLink() }
                    .buttonStyle(.bordered)
            }
        }
        .padding(.vertical, 4)
    }

    private func listingRow(_ listing: PublicSearchListing) -> some View {
        let stateText = listing.searching ? "Searching" : "Waiting"
        let helperText = "\(listing.helpers) \(listing.helpers == 1 ? "helper" : "helpers")"
        return HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(listing.title).font(.body.weight(.medium)).lineLimit(2)
                Label("\(stateText) · \(helperText)",
                      systemImage: listing.searching ? "dot.radiowaves.left.and.right" : "clock")
                    .font(.caption)
                    .foregroundStyle(listing.searching ? Color.accentColor : .secondary)
            }
            Spacer(minLength: 8)
            Button("Help") { join(listing: listing) }
                .buttonStyle(.borderedProminent).controlSize(.small).disabled(!canJoinNow)
        }
        .padding(.vertical, 2)
    }

    @ViewBuilder private func helpingSections(_ status: ClusterStatus) -> some View {
        Section {
            if let activeTitle = helper.activeTitle { LabeledContent("Search", value: activeTitle) }
            LabeledContent("Device name", value: status.name)
            if let address = helper.host { LabeledContent("Host") { Text(verbatim: address) } }
            LabeledContent("Active workers", value: "\(status.active) of \(status.workers)")
            LabeledContent("Worker limit", value: status.capacity.formatted())
        } header: {
            Label(status.state.title, systemImage: "person.3.fill").font(.headline).textCase(nil)
        }

        Section("Contribution") {
            let rate = status.rate.formatted(.number.precision(.fractionLength(0...1)))
            LabeledContent("Rate", value: "\(rate) seeds/s")
            LabeledContent("Tested seeds", value: status.tested.formatted())
            LabeledContent("Matches sent", value: status.matches.formatted())
        }
        .monospacedDigit()

        Section {
            if let error = helper.error { warningLabel(error) }
            Button(role: .destructive) {
                clearPendingLink(); helper.stop()
            } label: {
                Label("Stop helping", systemImage: "stop.fill").frame(maxWidth: .infinity)
            }
            .buttonStyle(.bordered)
        } footer: {
            #if os(iOS)
            Text("The screen stays awake while you help. Switching apps stops the helper. Searching uses battery power.")
            #else
            Text("Helping runs locally on your CPU cores. More workers use more power.")
            #endif
        }
    }

    private func warningLabel(_ message: String) -> some View {
        Label(message, systemImage: "exclamationmark.triangle")
            .foregroundStyle(.orange)
            .fixedSize(horizontal: false, vertical: true)
    }

    private func clearPendingLink() {
        pendingLink = nil
        shareLinkError = nil
    }

    private func acceptShareLink(_ raw: String) {
        guard let parsed = ClusterLink.parseJoin(raw) else {
            pendingLink = nil
            shareLinkError = "Paste or scan a valid Seed Seeker helper link."
            return
        }
        pendingLink = parsed
        shareLinkError = nil
    }

    private func join(listing: PublicSearchListing) {
        guard canJoinNow else { return }
        clearPendingLink(); helper.activeTitle = listing.title
        helper.communityWorkers = selectedWorkers; helper.capacity = selectedWorkers
        cluster.joinHelper(link: CommunityLobby.joinLink(origin: origin, listing: listing))
    }

    private func connectPendingShareLink() {
        guard canJoinNow, let pending = pendingLink else { return }
        clearPendingLink(); helper.activeTitle = nil
        helper.communityWorkers = selectedWorkers; helper.capacity = selectedWorkers
        cluster.joinHelper(link: pending.value)
    }

    private func loadLobby() async {
        refreshing = true
        defer { refreshing = false; loading = false }
        do {
            listings = try await CommunityLobby.fetch(origin: origin)
            loadError = nil
        } catch is CancellationError {
            return
        } catch {
            loadError = (error as? LocalizedError)?.errorDescription ?? "Could not load public searches."
        }
    }
}
