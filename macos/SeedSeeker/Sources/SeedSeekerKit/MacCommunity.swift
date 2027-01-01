// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

public struct CommunityView: View {
    private let cluster: ClusterSession
    private let onOpenEnvironments: (() -> Void)?
    private let origin: String
    private let fetch: @Sendable (String) async throws -> [PublicSearchListing]
    private var helper: ClusterHelper { cluster.helper }
    @State private var listings: [PublicSearchListing] = []
    @State private var loading = true
    @State private var refreshing = false
    @State private var loadError: String?
    @State private var nonce = 0
    @State private var filter = ""
    @State private var onlyActive = false

    public init(cluster: ClusterSession, onOpenEnvironments: (() -> Void)? = nil) {
        self.init(cluster: cluster, onOpenEnvironments: onOpenEnvironments, origin: CommunityLobby.resolvedOrigin()) {
            try await CommunityLobby.fetch(origin: $0)
        }
    }

    init(cluster: ClusterSession, onOpenEnvironments: (() -> Void)?, origin: String,
         fetch: @escaping @Sendable (String) async throws -> [PublicSearchListing]) {
        self.cluster = cluster
        self.onOpenEnvironments = onOpenEnvironments
        self.origin = origin
        self.fetch = fetch
    }

    private var workers: Binding<Int> {
        Binding {
            min(helper.maxWorkers, max(1, helper.communityWorkers ?? ProcessInfo.processInfo.activeProcessorCount / 2))
        } set: { value in
            helper.communityWorkers = min(helper.maxWorkers, max(1, value))
        }
    }

    private var blocked: String? {
        if cluster.status != nil { return "Disconnect the controller in Environments before helping or volunteering." }
        if cluster.hasFinders { return "Stop all running searches before helping or volunteering." }
        return nil
    }

    private var canJoin: Bool { cluster.canChangeRole && blocked == nil && helper.validName }
    private var lobbyPaused: Bool { helper.status != nil || cluster.guild.isActive }

    public var body: some View {
        Group {
            if lobbyPaused {
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        if let status = cluster.guild.status {
                            MacGuildLive(guild: cluster.guild, status: status)
                        } else if let status = helper.status {
                            MacHelping(helper: helper, status: status)
                        }
                        if let onOpenEnvironments {
                            Divider()
                            Button("Open Environments…", systemImage: "network", action: onOpenEnvironments)
                        }
                    }
                    .frame(maxWidth: 500).padding(20)
                    .frame(maxWidth: .infinity)
                }
                .defaultScrollAnchor(.center)
            } else {
                HStack(spacing: 0) {
                    lobby
                    Divider()
                    inspector
                }
            }
        }
        .background(Color.workspace)
        .tint(Color.seedAccent)
        .task(id: "\(nonce)-\(lobbyPaused)") {
            guard !lobbyPaused else {
                listings = []
                loadError = nil
                loading = true
                refreshing = false
                return
            }
            while !Task.isCancelled, !lobbyPaused {
                await refresh()
                do { try await Task.sleep(for: .seconds(15)) } catch { return }
            }
        }
    }

    private var inspector: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                NetworkHeading("This Mac", "desktopcomputer")
                MacWorkerSettings(helper: helper, workers: workers, inspector: true)
                Divider()
                NetworkHeading("Join by invitation", "envelope")
                MacJoinControls(cluster: cluster, enabled: canJoin, manual: false) { join($0, title: nil) }
                if let onOpenEnvironments {
                    Divider()
                    Button("Find Nearby Controllers…", systemImage: "network") {
                        cluster.select(.help)
                        onOpenEnvironments()
                    }.buttonStyle(.borderless)
                }
            }.padding(16)
        }
        .frame(width: 272)
        .inspectorBackground()
    }

    private var lobby: some View {
        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 10) {
                if origin != CommunityLobby.defaultOrigin { HostPreview(origin: origin) }
                if let blocked { NetworkNotice(blocked) }
                MacGuildVolunteer(guild: cluster.guild, origin: origin, blocked: blocked)
                HStack(spacing: 9) {
                    Text("Public searches").font(.body.weight(.medium))
                    if !listings.isEmpty {
                        Text(listings.count.formatted()).monospacedDigit().foregroundStyle(.secondary)
                    }
                    Spacer()
                    if !listings.isEmpty {
                        TextField("Filter by title", text: $filter).textFieldStyle(.roundedBorder).frame(maxWidth: 200)
                        Toggle("Searching now", isOn: $onlyActive)
                    }
                    if refreshing { ProgressView().controlSize(.small) }
                    Button("Refresh", systemImage: "arrow.clockwise") { nonce += 1 }
                        .labelStyle(.iconOnly).navigationButton()
                        .keyboardShortcut("r").disabled(refreshing).help("Refresh public searches  ⌘R")
                }
                if let error = helper.error { NetworkNotice(error) }
                if let loadError, !listings.isEmpty { NetworkNotice(loadError + " Showing the last available list.") }
            }.padding(.horizontal, 16).padding(.vertical, 11)
            Divider()
            let visible = Self.filtered(listings, matching: filter, onlyActive: onlyActive)
            if listings.isEmpty {
                emptyLobby
            } else if visible.isEmpty {
                VStack(spacing: 10) {
                    Text("No matching searches").font(.body.weight(.medium))
                    Button("Reset Filters") { filter = ""; onlyActive = false }
                }.frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                List(visible) { listing in
                    HStack(spacing: 10) {
                        Image(systemName: listing.searching ? "waveform" : "clock")
                            .foregroundStyle(listing.searching ? Color.seedAccent : .secondary).frame(width: 20)
                        Text(verbatim: listing.title).fontWeight(.medium).lineLimit(2)
                        Spacer()
                        Text(listing.searching ? "Searching" : "Waiting")
                            .foregroundStyle(.secondary).frame(width: 68, alignment: .leading)
                        Text("\(listing.helpers) \(listing.helpers == 1 ? "helper" : "helpers")")
                            .monospacedDigit().foregroundStyle(.secondary).frame(width: 82, alignment: .trailing)
                        Button("Help") { join(listing) }.buttonStyle(.bordered)
                            .disabled(!canJoin).accessibilityLabel("Help with " + listing.title)
                    }.padding(.vertical, 6)
                }.listStyle(.plain).scrollContentBackground(.hidden)
            }
        }
    }

    private var emptyLobby: some View {
        VStack(spacing: 10) {
            if loading {
                ProgressView().controlSize(.small)
                Text("Looking for searches…").foregroundStyle(.secondary)
            } else {
                Text(loadError == nil ? "No public searches yet" : "Can’t reach the lobby")
                    .font(.system(size: 14, weight: .medium))
                if let loadError {
                    Text(loadError).foregroundStyle(.secondary)
                    Button("Try Again") { nonce += 1 }.disabled(refreshing)
                } else if let onOpenEnvironments {
                    Button("Host a Private Search…") {
                        cluster.select(.control)
                        onOpenEnvironments()
                    }.buttonStyle(.borderless)
                }
            }
        }.multilineTextAlignment(.center).frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    static func filtered(_ listings: [PublicSearchListing], matching: String, onlyActive: Bool) -> [PublicSearchListing] {
        let needle = matching.trimmingCharacters(in: .whitespacesAndNewlines)
        return listings.filter {
            (!onlyActive || $0.searching) && (needle.isEmpty || $0.title.localizedCaseInsensitiveContains(needle))
        }
    }

    private func join(_ listing: PublicSearchListing) {
        join(CommunityLobby.joinLink(origin: origin, listing: listing), title: listing.title)
    }

    private func join(_ link: String, title: String?) {
        guard canJoin else { return }
        helper.activeTitle = title
        helper.capacity = workers.wrappedValue
        helper.communityWorkers = helper.capacity
        cluster.joinHelper(link: link)
    }

    private func refresh() async {
        refreshing = true
        defer {
            if !Task.isCancelled {
                refreshing = false
                loading = false
            }
        }
        do {
            let result = try await fetch(origin)
            guard !Task.isCancelled else { return }
            listings = result
            loadError = nil
        } catch {
            guard !Task.isCancelled else { return }
            loadError = (error as? CommunityLobbyError)?.errorDescription ?? "Couldn’t load public searches. Check your connection."
        }
    }
}
#endif
