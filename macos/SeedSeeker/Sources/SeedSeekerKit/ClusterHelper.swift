// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import Observation
import os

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
    private let command: @Sendable (Data) throws -> Data
    var address = ""
    private(set) var discovered: [ClusterDiscoveredHost] = []
    private(set) var discovering = false
    private(set) var host: String?
    private(set) var status: ClusterStatus?
    private(set) var error: String?
    var name: String
    var capacity = 1
    let maxWorkers: Int
    var isBlocked: @MainActor () -> Bool = { false }
    private var discoveryGeneration = 0
    @ObservationIgnored private let discoveryTask = OSAllocatedUnfairLock<Task<Void, Never>?>(initialState: nil)

    init(name: String, availableWorkers: Int = EngineInfo.availableWorkers,
         command: @escaping @Sendable (Data) throws -> Data = ClusterRequest.engineCommand) {
        self.name = name
        self.maxWorkers = min(1024, max(1, availableWorkers))
        self.command = command
    }

    deinit {
        discoveryTask.withLock {
            $0?.cancel()
            $0 = nil
        }
    }

    var trimmedAddress: String { address.trimmingCharacters(in: .whitespacesAndNewlines) }
    var validName: Bool { ClusterDeviceName.validated(name) != nil }
    var canQuickJoin: Bool {
        status == nil && !isBlocked() && validName && (1...maxWorkers).contains(capacity)
    }
    var canJoin: Bool {
        canQuickJoin && !trimmedAddress.isEmpty
    }

    func refreshDiscovery() {
        guard status == nil else { return }
        cancelDiscovery()
        discoveryGeneration += 1
        let generation = discoveryGeneration
        discovering = true
        let command = self.command
        let task = Task.detached { [weak self] in
            let hosts: [ClusterDiscoveredHost]?
            if !Task.isCancelled,
               let payload = try? JSONEncoder().encode(ClusterRequest(type: "discover")),
               let data = try? command(payload),
               let response = try? JSONDecoder().decode(ClusterDiscoveryResponse.self, from: data) {
                hosts = response.hosts
            } else {
                hosts = nil
            }
            await MainActor.run { [weak self] in
                guard let self, !Task.isCancelled, self.discoveryGeneration == generation else { return }
                self.discovering = false
                self.discoveryTask.withLock { $0 = nil }
                self.discovered = hosts ?? []
            }
        }
        discoveryTask.withLock { $0 = task }
    }

    func discover() async {
        refreshDiscovery()
        let task = discoveryTask.withLock { $0 }
        await task?.value
    }

    func join() {
        join(address: address)
    }

    func join(address target: String) {
        let cleaned = target.trimmingCharacters(in: .whitespacesAndNewlines)
        guard canQuickJoin, !cleaned.isEmpty, let trimmedName = ClusterDeviceName.validated(name) else { return }
        cancelDiscovery()
        host = cleaned
        update(ClusterRequest(type: "join", address: cleaned, name: trimmedName, capacity: capacity))
    }

    func poll() {
        guard status != nil else { return }
        update(ClusterRequest(type: "status"))
    }

    func stop() {
        cancelDiscovery()
        error = nil
        if status != nil { leave() }
        else { host = nil }
    }

    /// Allow a brief flush on desktop termination, even just after a leave.
    func shutdown() {
        cancelDiscovery()
        leave(type: "shutdown")
    }

    private func cancelDiscovery() {
        discoveryGeneration += 1
        discovering = false
        discoveryTask.withLock {
            $0?.cancel()
            $0 = nil
        }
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
                if error == nil { error = "Disconnected from the controller." }
            default:
                status = next
            }
        } catch {
            // A join can succeed even when we cannot decode its response.
            self.error = "Couldn’t read the helper status. Try again."
            leave()
        }
    }
}
