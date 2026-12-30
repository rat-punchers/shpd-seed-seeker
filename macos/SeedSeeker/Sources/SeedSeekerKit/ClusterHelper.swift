// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import Observation

struct ClusterStatus: Decodable {
    enum State: String, Decodable {
        case idle, connecting, ready, searching, disabled, reconnecting, error
    }

    let state: State
    let name: String
    let workers, capacity, active: Int
    let tested, matches: UInt64
    let rate: Double
    let error: String?
}

/// One Environments panel owns the process-wide helper. Leave returns
/// immediately, even as iOS suspends the app.
@MainActor @Observable
final class ClusterHelper {
    private let command: (Data) throws -> Data
    private var link: String?
    private(set) var host: String?
    private(set) var status: ClusterStatus?
    private(set) var error: String?
    var name: String
    var capacity = 1
    let maxWorkers: Int
    var isBlocked: @MainActor () -> Bool = { false }

    init(name: String, availableWorkers: Int = EngineInfo.availableWorkers,
         command: @escaping (Data) throws -> Data = ClusterRequest.engineCommand) {
        self.name = name
        self.maxWorkers = min(1024, max(1, availableWorkers))
        self.command = command
    }

    var validName: Bool { ClusterDeviceName.validated(name) != nil }
    var canJoin: Bool {
        status == nil && !isBlocked() && link != nil && validName && (1...maxWorkers).contains(capacity)
    }

    func paste(_ text: String) {
        guard status == nil else { return }
        let invitation = ClusterLink(text, kind: .join)
        link = invitation?.value
        host = invitation?.origin
        error = invitation == nil ? "Paste a one-time helper link from the controller." : nil
    }

    func join() {
        guard canJoin, let link, let trimmedName = ClusterDeviceName.validated(name) else { return }
        self.link = nil
        update(ClusterRequest(type: "join", link: link, name: trimmedName, capacity: capacity))
    }

    func poll() {
        guard status != nil else { return }
        update(ClusterRequest(type: "status"))
    }

    func stop() {
        link = nil
        error = nil
        if status != nil { leave() }
        else { host = nil }
    }

    /// Allow a brief flush on desktop termination, even just after a leave.
    func shutdown() {
        link = nil
        leave(type: "shutdown")
    }

    private func leave(type: String = "leave") {
        do {
            _ = try command(JSONEncoder().encode(ClusterRequest(type: type)))
            status = nil
            host = nil
        } catch {
            self.error = "Couldn’t confirm that helping stopped. Try again or quit Seed Seeker to disconnect."
        }
    }

    private func update(_ request: ClusterRequest) {
        do {
            let data = try command(JSONEncoder().encode(request))
            let next = try JSONDecoder().decode(ClusterStatus.self, from: data)
            error = next.error
            switch next.state {
            case .idle, .error:
                status = nil
                host = nil
                if error == nil { error = "Disconnected. Request a new link from the controller." }
            default:
                status = next
            }
        } catch {
            // A join can succeed even when we cannot decode its response.
            self.error = "Couldn’t read the helper status. Request a new link from the controller."
            leave()
        }
    }
}
