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
        if cluster.status != nil { return "Disconnect the controller in Environments before helping." }
        if cluster.hasFinders { return "Stop all running searches before helping." }
        return nil
    }

    private var canJoin: Bool { cluster.canChangeRole && blocked == nil && helper.validName }

    public var body: some View {
        NetworkPage { wide in
            if let status = helper.status {
                MacHelping(helper: helper, status: status)
            } else {
                heading
                if let blocked { NetworkNotice(blocked) }
                if let error = helper.error { NetworkNotice(error) }
                let layout = wide ? AnyLayout(HStackLayout(alignment: .top, spacing: 20)) : AnyLayout(VStackLayout(spacing: 18))
                layout {
                    VStack(alignment: .leading, spacing: 18) {
                        lobby
                        MacJoinCard(cluster: cluster, enabled: canJoin, manual: false) { join($0, title: nil) }
                    }
                    VStack(alignment: .leading, spacing: 16) {
                        MacWorkerCard(helper: helper, workers: workers)
                        if let onOpenEnvironments {
                            NetworkCard {
                                NetworkHeading("Nearby devices", "network")
                                Text("Help a controller on your LAN or tailnet. Nearby devices appear in Environments.")
                                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                                Button("Find Controllers…", systemImage: "arrow.up.forward") {
                                    cluster.select(.help)
                                    onOpenEnvironments()
                                }
                            }
                        }
                    }
                    .frame(width: wide ? 312 : nil)
                }
            }
            if helper.status != nil, let onOpenEnvironments {
                Button("Open Environments", systemImage: "network", action: onOpenEnvironments)
            }
        }
        .tint(Color.iris)
        .task(id: "\(nonce)-\(helper.status != nil)") {
            guard helper.status == nil else { listings = []; return }
            while !Task.isCancelled, helper.status == nil {
                await refresh()
                do { try await Task.sleep(for: .seconds(15)) } catch { return }
            }
        }
    }

    private var heading: some View {
        HStack(spacing: 14) {
            VStack(alignment: .leading, spacing: 5) {
                Text("Community").font(.system(size: 29, weight: .bold, design: .serif))
                Text("Lend spare CPU time to another player’s seed search. No account needed.").foregroundStyle(.secondary)
            }
            Spacer()
            if refreshing { ProgressView().controlSize(.small) }
            Button("Refresh", systemImage: "arrow.clockwise") { nonce += 1 }
                .keyboardShortcut("r").disabled(refreshing).help("Refresh public searches  ⌘R")
        }.padding(.bottom, 5)
    }

    @ViewBuilder private var lobby: some View {
        if origin != CommunityLobby.defaultOrigin { HostPreview(origin: origin) }
        if listings.isEmpty {
            emptyLobby
        } else {
            NetworkCard {
                HStack {
                    NetworkHeading("Public searches", "person.3.fill")
                    Spacer()
                    Text("\(listings.count) listed").monospacedDigit().foregroundStyle(.secondary)
                }
                if let loadError { NetworkNotice(loadError + " Showing the last available list.") }
                Text("Joining shares your device name and IP address with the host.")
                    .font(.callout).foregroundStyle(.secondary)
                HStack {
                    TextField("Filter by title", text: $filter).textFieldStyle(.roundedBorder)
                    Toggle("Searching now", isOn: $onlyActive).toggleStyle(.checkbox)
                }
                let visible = Self.filtered(listings, matching: filter, onlyActive: onlyActive)
                if visible.isEmpty {
                    ContentUnavailableView {
                        Label("No matching searches", systemImage: "magnifyingglass")
                    } actions: {
                        Button("Reset filters") { filter = ""; onlyActive = false }
                    }.frame(minHeight: 180)
                } else {
                    LazyVStack(spacing: 12) {
                        ForEach(visible) { listing in
                            if listing.id != visible.first?.id { Divider() }
                            listingRow(listing)
                        }
                    }
                }
            }
        }
    }

    private var emptyLobby: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label("PUBLIC SEARCHES", systemImage: "person.3.fill")
                .font(.caption.weight(.bold)).tracking(1.3).foregroundStyle(Color(rgb: 0xffc885))
            if loading {
                ProgressView().controlSize(.small).colorScheme(.dark)
                Text("Looking for searches…").font(.headline)
            } else {
                Text(loadError == nil ? "No public searches yet" : "Can’t reach the lobby")
                    .font(.system(size: 28, weight: .bold, design: .serif))
                    .fixedSize(horizontal: false, vertical: true)
                Text(loadError ?? "New searches appear here automatically. We check every 15 seconds.")
                    .font(.body).foregroundStyle(Color(rgb: 0xd6d5ec))
                    .fixedSize(horizontal: false, vertical: true)
                if loadError != nil {
                    Button("Try again") { nonce += 1 }.disabled(refreshing)
                        .buttonStyle(.borderedProminent).tint(Color.action)
                } else if let onOpenEnvironments {
                    Button {
                        cluster.select(.control)
                        onOpenEnvironments()
                    } label: {
                        Label("Host a private search…", systemImage: "antenna.radiowaves.left.and.right")
                            .font(.body.weight(.semibold)).foregroundStyle(Color(rgb: 0x2a1f36))
                            .padding(.horizontal, 14).frame(height: 33)
                            .background(Color(rgb: 0xffd18b), in: Capsule())
                    }
                    .buttonStyle(.plain).padding(.top, 6)
                }
            }
        }
        .foregroundStyle(.white)
        .frame(maxWidth: 269, alignment: .leading).padding(28)
        .frame(maxWidth: .infinity, minHeight: 331, alignment: .leading)
        .background { Campfire() }.clipShape(RoundedRectangle(cornerRadius: 17))
    }

    @ViewBuilder private func listingRow(_ listing: PublicSearchListing) -> some View {
        let status = "\(listing.searching ? "Searching" : "Waiting")  ·  \(listing.helpers) \(listing.helpers == 1 ? "helper" : "helpers")"
        if listings.first == listing {
            VStack(alignment: .leading, spacing: 9) {
                Label("RECOMMENDED", systemImage: "sparkles")
                    .font(.caption.bold()).tracking(1.2).foregroundStyle(Color(rgb: 0xffd18b))
                Text(verbatim: listing.title).font(.system(size: 18, weight: .semibold))
                    .fixedSize(horizontal: false, vertical: true)
                HStack(spacing: 12) {
                    Button("Help now") { join(listing) }.buttonStyle(.borderedProminent).tint(Color.action)
                        .disabled(!canJoin).accessibilityLabel("Help with " + listing.title)
                    Text(status).font(.callout)
                }
            }
            .foregroundStyle(.white)
            .frame(maxWidth: 334, alignment: .leading)
            .padding(18).frame(maxWidth: .infinity, minHeight: 142, alignment: .leading)
            .background { Campfire() }.clipShape(RoundedRectangle(cornerRadius: 10))
        } else {
            HStack(spacing: 12) {
                Image(systemName: listing.searching ? "waveform" : "clock")
                    .foregroundStyle(listing.searching ? Color.shatteredMint : .secondary)
                    .font(.title3).frame(width: 24)
                VStack(alignment: .leading, spacing: 5) {
                    Text(verbatim: listing.title).font(.headline).fixedSize(horizontal: false, vertical: true)
                    Text(status).font(.callout).foregroundStyle(.secondary)
                }
                Spacer()
                Button("Help") { join(listing) }.disabled(!canJoin)
                    .accessibilityLabel("Help with " + listing.title)
            }.padding(.vertical, 2)
        }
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
        defer { refreshing = false; loading = false }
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
