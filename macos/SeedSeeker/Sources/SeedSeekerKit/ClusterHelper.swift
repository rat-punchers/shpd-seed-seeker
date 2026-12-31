// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import Observation
import os
#if os(iOS)
import UIKit
#endif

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

/// Process-wide helper owned by `ClusterSession` across tab switches and panels.
/// Leave returns immediately, even as iOS suspends the app.
@MainActor @Observable
final class ClusterHelper {
    private let command: @Sendable (Data) throws -> Data
    var address = ""
    private(set) var discovered: [ClusterDiscoveredHost] = []
    private(set) var discovering = false
    private(set) var host: String?
    private(set) var status: ClusterStatus?
    private(set) var error: String?
    var activeTitle: String?
    var communityWorkers: Int?
    var name: String
    var capacity = 1
    let maxWorkers: Int
    var isBlocked: @MainActor () -> Bool = { false }
    private var discoveryGeneration = 0
    @ObservationIgnored private let discoveryTask = OSAllocatedUnfairLock<Task<Void, Never>?>(initialState: nil)
    @ObservationIgnored private let polling = OSAllocatedUnfairLock<Task<Void, Never>?>(initialState: nil)
    #if os(iOS)
    @ObservationIgnored private let previousIdleTimer = OSAllocatedUnfairLock<Bool?>(initialState: nil)
    #endif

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
        polling.withLock {
            $0?.cancel()
            $0 = nil
        }
        #if os(iOS)
        if let previous = previousIdleTimer.withLock({ let p = $0; $0 = nil; return p }) {
            Task { @MainActor in UIApplication.shared.isIdleTimerDisabled = previous }
        }
        #endif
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

    /// Stops background discovery and clears transient state without stopping an active helper.
    func clearDraft() {
        guard status == nil else { return }
        cancelDiscovery()
        host = nil
        error = nil
    }

    func failDraft(_ message: String) {
        guard status == nil else { return }
        activeTitle = nil
        host = nil
        error = message
    }

    func join() {
        join(address: address)
    }

    func join(address target: String) {
        let cleaned = target.trimmingCharacters(in: .whitespacesAndNewlines)
        guard canQuickJoin, !cleaned.isEmpty, let trimmedName = ClusterDeviceName.validated(name) else { return }
        cancelDiscovery()
        host = ClusterLink.displayHost(for: cleaned)
        update(ClusterRequest(type: "join", address: cleaned, name: trimmedName, capacity: capacity))
    }

    func poll() {
        guard status != nil else { return }
        update(ClusterRequest(type: "status"))
    }

    func stop() {
        cancelDiscovery()
        error = nil
        activeTitle = nil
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
            stopPolling()
            status = nil
            host = nil
            activeTitle = nil
        } catch {
            self.error = "Couldn’t confirm that helping stopped. Try again or quit Seed Seeker to disconnect."
        }
    }

    private func startPollingIfNeeded() {
        keepAwake(true)
        if polling.withLock({ $0 == nil }) {
            let task = Task { [weak self] in
                while !Task.isCancelled {
                    do { try await Task.sleep(for: .seconds(1)) } catch { return }
                    guard let self else { return }
                    self.poll()
                }
            }
            polling.withLock { $0 = task }
        }
    }

    private func stopPolling() {
        polling.withLock {
            $0?.cancel()
            $0 = nil
        }
        keepAwake(false)
    }

    private func keepAwake(_ awake: Bool) {
        #if os(iOS)
        let app = UIApplication.shared
        if awake {
            let alreadySet = previousIdleTimer.withLock { previous -> Bool in
                if previous != nil { return true }
                previous = app.isIdleTimerDisabled
                return false
            }
            if !alreadySet { app.isIdleTimerDisabled = true }
        } else if let previous = previousIdleTimer.withLock({ let p = $0; $0 = nil; return p }) {
            app.isIdleTimerDisabled = previous
        }
        #endif
    }

    private func update(_ request: ClusterRequest) {
        do {
            let data = try command(JSONEncoder().encode(request))
            let next = try JSONDecoder().decode(ClusterStatus.self, from: data)
            error = next.error
            switch next.state {
            case .idle, .error:
                stopPolling()
                status = nil
                host = nil
                activeTitle = nil
                if error == nil { error = "Disconnected from the controller." }
            default:
                status = next
                startPollingIfNeeded()
            }
        } catch {
            // A join can succeed even when we cannot decode its response.
            self.error = "Couldn’t read the helper status. Try again."
            leave()
        }
    }
}
