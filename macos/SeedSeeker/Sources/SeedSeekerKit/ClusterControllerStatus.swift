// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

/// Response to `{"type":"suggestHost"}`.
struct ClusterHostSuggestion: Decodable, Equatable {
    let host: String
    let port: UInt16
}

/// The complete response to every controller command, including mutations.
struct ClusterControllerStatus: Decodable {
    enum State: String, Decodable {
        case idle, connecting, online, reconnecting, error
    }

    struct Invitation: Decodable {
        let link: String
        let expiresAt: UInt64

        var expiration: Date {
            Date(timeIntervalSince1970: Double(expiresAt) / 1_000)
        }
    }

    struct Peer: Decodable, Identifiable {
        let id, kind, name: String
        let workers, capacity, active: Int
        let enabled, online: Bool
        let tested, matches: UInt64
        let rate: Double
        let error: String?

        var activity: String {
            if !online { return "Offline" }
            if !enabled { return "Disabled" }
            if active == 0 { return "Ready" }
            return "\(active) of \(workers) active"
        }
    }

    let state: State
    let hosting: Bool
    let origin, error: String?
    let local, searching, waiting: Bool
    let tested, matches, localTested, localMatches: UInt64
    let rate, localRate: Double
    let invite: Invitation?
    let peers: [Peer]

    private enum CodingKeys: String, CodingKey {
        case state, hosting, origin, error, local, searching, waiting
        case tested, matches, localTested, localMatches
        case rate, localRate, invite, peers
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        state = try c.decode(State.self, forKey: .state)
        hosting = try c.decodeIfPresent(Bool.self, forKey: .hosting) ?? false
        origin = try c.decodeIfPresent(String.self, forKey: .origin)
        error = try c.decodeIfPresent(String.self, forKey: .error)
        local = try c.decode(Bool.self, forKey: .local)
        searching = try c.decode(Bool.self, forKey: .searching)
        waiting = try c.decode(Bool.self, forKey: .waiting)
        tested = try c.decode(UInt64.self, forKey: .tested)
        matches = try c.decode(UInt64.self, forKey: .matches)
        localTested = try c.decode(UInt64.self, forKey: .localTested)
        localMatches = try c.decode(UInt64.self, forKey: .localMatches)
        rate = try c.decode(Double.self, forKey: .rate)
        localRate = try c.decode(Double.self, forKey: .localRate)
        invite = try c.decodeIfPresent(Invitation.self, forKey: .invite)
        peers = try c.decode([Peer].self, forKey: .peers)
    }

    var isActive: Bool { state != .idle && state != .error }

    var liveRate: Double {
        guard searching, !waiting, local || peers.contains(where: { $0.online && $0.enabled }) else { return 0 }
        return rate
    }

    var onlineHelperCount: Int {
        peers.reduce(0) { $0 + ($1.online ? 1 : 0) }
    }

    var title: String {
        switch state {
        case .idle: "Disconnected"
        case .connecting: hosting ? "Starting host…" : "Connecting…"
        case .reconnecting: "Reconnecting…"
        case .online where waiting: "Waiting for workers"
        case .online where searching: "Searching together"
        case .online: hosting ? "Hosting" : "Connected"
        case .error: "Disconnected"
        }
    }

    var finderSummary: String {
        guard state == .online, !waiting else { return title }
        let count = onlineHelperCount
        return "\(title) · \(count) \(count == 1 ? "helper" : "helpers")"
    }
}
