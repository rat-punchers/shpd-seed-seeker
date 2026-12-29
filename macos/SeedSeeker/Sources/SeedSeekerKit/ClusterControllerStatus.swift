// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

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
    let origin, error: String?
    let local, searching, waiting: Bool
    let tested, matches, localTested, localMatches: UInt64
    let rate, localRate: Double
    let invite: Invitation?
    let peers: [Peer]

    var isActive: Bool { state != .idle && state != .error }

    var liveRate: Double {
        guard searching, !waiting, local || peers.contains(where: { $0.online && $0.enabled }) else { return 0 }
        return rate
    }

    var title: String {
        switch state {
        case .idle: "Disconnected"
        case .connecting: "Connecting…"
        case .reconnecting: "Reconnecting…"
        case .online where waiting: "Waiting for workers"
        case .online where searching: "Searching together"
        case .online: "Connected"
        case .error: "Disconnected"
        }
    }
}
