// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
import SwiftUI

@MainActor @Observable
final class PublicBoard {
    let origin: String
    private let fetch: @Sendable (String) async throws -> [PublicSearchListing]
    private(set) var listings: [PublicSearchListing] = []
    private(set) var error: String?
    private(set) var refreshing = false
    private var generation = 0
    var browsing = false

    init(origin: String = CommunityLobby.resolvedOrigin(),
         fetch: @escaping @Sendable (String) async throws -> [PublicSearchListing] = { try await CommunityLobby.fetch(origin: $0) }) {
        self.origin = origin
        self.fetch = fetch
    }

    func refresh() async {
        guard browsing else { return }
        generation += 1
        let current = generation
        refreshing = true
        defer { if current == generation { refreshing = false } }
        do {
            let next = try await fetch(origin)
            guard current == generation, !Task.isCancelled else { return }
            listings = next
            error = nil
        } catch {
            guard current == generation, !Task.isCancelled, !(error is CancellationError) else { return }
            self.error = (error as? CommunityLobbyError)?.errorDescription ?? "Couldn’t reach the public lobby. Check your connection."
        }
    }

    func close() {
        generation += 1
        browsing = false
        refreshing = false
        listings.removeAll()
        error = nil
    }
}

public struct iOSCommunityView: View {
    private let cluster: ClusterSession
    private let onOpenEnvironments: () -> Void
    private var helper: ClusterHelper { cluster.helper }
    @Environment(\.scenePhase) private var phase
    @State private var board = PublicBoard()
    @State private var invite: HelperInvitation?
    @State private var invalid = false
    @State private var camera = false
    @State private var scanned: String?
    @State private var showSettings = false
    @State private var refreshID = 0
    @State private var searchFilter = ""
    private var visibleListings: [PublicSearchListing] {
        let text = searchFilter.trimmingCharacters(in: .whitespacesAndNewlines)
        return text.isEmpty ? board.listings : board.listings.filter { $0.title.localizedCaseInsensitiveContains(text) }
    }

    public init(cluster: ClusterSession, onOpenEnvironments: @escaping () -> Void) {
        self.cluster = cluster
        self.onOpenEnvironments = onOpenEnvironments
    }

    init(cluster: ClusterSession, board: PublicBoard, onOpenEnvironments: @escaping () -> Void) {
        self.cluster = cluster
        self.onOpenEnvironments = onOpenEnvironments
        _board = State(initialValue: board)
    }

    private var blocked: String? {
        if cluster.status != nil { return "Disconnect in Environments before helping." }
        if cluster.hasFinders { return "Stop the search in Finder before helping." }
        return nil
    }

    private var helping: Bool { helper.status != nil || cluster.guild.status != nil }

    private var polling: Bool {
        phase == .active && board.browsing && !helping && invite == nil && !camera
    }

    public var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                if let status = cluster.guild.status {
                    iOSGuildDashboard(guild: cluster.guild, status: status)
                } else if let status = helper.status {
                    HelpingDashboard(helper: helper, status: status)
                } else {
                    browse.padding(.horizontal, 18)
                }
                environmentButton.padding(.horizontal, 18)
            }
            .frame(maxWidth: 960)
            .padding(.top, 12).padding(.bottom, 18)
            .frame(maxWidth: .infinity)
        }
        .scrollDismissesKeyboard(.interactively)
        .background(IOSDesign.background)
        .task(id: "\(polling)-\(refreshID)") {
            guard polling else { return }
            while !Task.isCancelled && polling {
                await board.refresh()
                do { try await Task.sleep(for: .seconds(15)) } catch { return }
            }
        }
        .sheet(isPresented: $camera, onDismiss: {
            if let scanned { accept(scanned) }
            scanned = nil
        }) { NetworkScanner { scanned = $0 } }
        .sheet(item: $invite) { pending in
            JoinReview(session: cluster, invite: pending, community: true)
        }
        .onChange(of: phase) { _, next in
            if next != .active { clearPreview() }
            if next == .background { board.close() }
        }
        .onChange(of: board.browsing) { _, browsing in if !browsing { searchFilter = "" } }
        .onChange(of: helping, initial: true) { _, active in
            if active {
                camera = false
                clearPreview()
                board.close()
            }
        }
        .onChange(of: cluster.status != nil) { _, active in if active { clearPreview() } }
        .onChange(of: helper.error) { _, error in if error != nil { clearPreview() } }
        .onDisappear { clearPreview(); board.close() }
    }

    private var browse: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let blocked { NetworkNote(blocked, warning: true) }
            if let error = helper.error { NetworkNote(error, warning: true) }
            NetworkColumns {
                iOSGuildVolunteer(guild: cluster.guild, origin: board.origin, blocked: blocked != nil)
                NetworkPanel {
                    HStack {
                        NetworkHeading("Public searches")
                        Spacer()
                        if board.browsing {
                            if board.refreshing { ProgressView().controlSize(.small) }
                            else {
                                Button("Refresh", systemImage: "arrow.clockwise") { refreshID += 1 }
                                    .labelStyle(.iconOnly).frame(minWidth: 44, minHeight: 44)
                            }
                        }
                    }
                    if board.browsing {
                        lobby
                    } else {
                        Text("Choose a search and set how many CPU workers to share.")
                            .font(.subheadline).foregroundStyle(.secondary)
                        NetworkAction("Browse searches", "magnifyingglass") { board.browsing = true }
                        NetworkNote("No account required. Stop at any time.", "person.crop.circle")
                        if board.origin != CommunityLobby.defaultOrigin {
                            NetworkNote("Custom lobby · \(board.origin)", warning: true)
                        }
                    }
                }
            } right: {
                NetworkPanel {
                    NetworkHeading("Join by invitation")
                    InviteActions(onPaste: accept, scan: { camera = true })
                        .disabled(blocked != nil)
                    if invalid { NetworkNote(HelperInvitation.invalidMessage, warning: true) }
                    NetworkNote("You’ll see the host before you connect.", "lock.shield")
                }
                Button { showSettings.toggle() } label: {
                    HStack(spacing: 12) {
                        Text("This device").font(.headline)
                        Spacer()
                        Text("\(helper.communityLimit) \(helper.communityLimit == 1 ? "worker" : "workers")").font(.subheadline).foregroundStyle(.secondary)
                        Image(systemName: showSettings ? "chevron.up" : "chevron.down").font(.caption.bold())
                    }
                    .padding(.horizontal, 16).padding(.vertical, 14)
                    .background(IOSDesign.surface, in: .rect(cornerRadius: 16))
                }.buttonStyle(.plain)
                if showSettings { DeviceSettings(helper: helper, workers: Bindable(helper).communityLimit) }
            }
        }
    }

    @ViewBuilder private var lobby: some View {
        if let message = board.error {
            if board.listings.isEmpty {
                NetworkHeading("Lobby unavailable")
            }
            NetworkNote(message, warning: true)
            if board.listings.isEmpty {
                Button("Try again", systemImage: "arrow.clockwise") { refreshID += 1 }
                    .buttonStyle(.bordered).disabled(board.refreshing)
            } else { Text("Showing the last available searches.").font(.footnote) }
        } else if board.listings.isEmpty {
            if board.refreshing {
                Text("Looking for active searches…").foregroundStyle(.secondary)
            } else {
                Label("No searches right now", systemImage: "moon.stars.fill")
                    .font(.headline).foregroundStyle(IOSDesign.accent)
                Text("This list updates every 15 seconds. You can also join by invite or host a private search.")
                    .font(.subheadline).foregroundStyle(.secondary)
            }
        }
        if !board.listings.isEmpty {
            if board.listings.count > 1 || !searchFilter.isEmpty {
                HStack {
                    Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                    TextField("Search by title", text: $searchFilter).autocorrectionDisabled()
                    if !searchFilter.isEmpty {
                        Button("Clear", systemImage: "xmark.circle.fill") { searchFilter = "" }
                            .labelStyle(.iconOnly).frame(minWidth: 44, minHeight: 44)
                    }
                }
                .padding(.horizontal, 12).frame(minHeight: 48)
                .background(IOSDesign.background, in: .rect(cornerRadius: 14))
            }
            if visibleListings.isEmpty { Text("No matching titles").foregroundStyle(.secondary) }
        }
        ForEach(visibleListings) { listing in
            Divider()
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 5) {
                    Text(verbatim: listing.title).font(.headline)
                    let state = listing.searching ? "Searching" : "Waiting"
                    Label("\(state) · \(listing.helpers) \(listing.helpers == 1 ? "helper" : "helpers")",
                          systemImage: listing.searching ? "waveform" : "clock")
                        .font(.caption).foregroundStyle(listing.searching ? IOSDesign.accent : .secondary)
                    if listing.id == board.listings.first?.id {
                        Text("Recommended").font(.caption.bold()).foregroundStyle(IOSDesign.accent)
                    }
                }
                Spacer()
                Button("Help") {
                    let link = CommunityLobby.joinLink(origin: board.origin, listing: listing)
                    accept(link)
                    invite?.title = listing.title
                }
                .accessibilityLabel("Help \(listing.title)")
                .buttonStyle(.bordered).disabled(blocked != nil)
            }
        }
        Button("Close lobby") { board.close() }.frame(maxWidth: .infinity, minHeight: 44)
    }

    private var environmentButton: some View {
        Button {
            clearPreview()
            board.close()
            onOpenEnvironments()
        } label: {
            HStack(spacing: 14) {
                Image(systemName: "network").font(.body).foregroundStyle(IOSDesign.accent)
                VStack(alignment: .leading, spacing: 4) {
                    Text("Environments").font(.headline)
                    Text(cluster.guild.status?.state.title ?? cluster.finderTitle ?? "Host or join a private search")
                        .font(.subheadline).foregroundStyle(.secondary)
                }
                Spacer()
                Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(IOSDesign.accent)
            }
            .multilineTextAlignment(.leading)
            .padding(17)
            .background(IOSDesign.surface, in: .rect(cornerRadius: 16))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Open Environments")
    }

    private func accept(_ value: String) {
        guard phase == .active, blocked == nil, !helping else { return }
        invite = HelperInvitation.parse(value)
        invalid = invite == nil
    }

    private func clearPreview() {
        invite = nil
        scanned = nil
        invalid = false
    }
}
#endif
