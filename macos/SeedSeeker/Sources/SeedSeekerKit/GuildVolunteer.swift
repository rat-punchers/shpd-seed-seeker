// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import Observation
import os
#if os(iOS)
import UIKit
#endif

public struct GuildStatus: Decodable, Equatable, Sendable {
    public enum State: String, Decodable, Sendable {
        case idle, scheduled, connecting, standby, working, reconnecting, error

        public var title: String {
            switch self {
            case .idle: "Not volunteering"
            case .scheduled: "Scheduled pause"
            case .connecting: "Connecting…"
            case .standby: "Standing by"
            case .working: "Boosting searches"
            case .reconnecting: "Reconnecting…"
            case .error: "Unable to volunteer"
            }
        }
    }

    public let state: State
    public let origin: String
    public let workers: Int
    public let volunteers: Int
    public let searches: Int
    public let tested: UInt64
    public let packets: UInt64
    public let rate: Double
    public let schedule: VolunteerSchedule
    public let nextWindow: String?
    public let error: String?

    public var isActive: Bool { state != .idle && state != .error }
}

/// Process-wide Seed Guild pool volunteer owned by `ClusterSession`.
@MainActor @Observable
public final class GuildVolunteer {
    private let command: @Sendable (Data) throws -> Data
    private let defaults: UserDefaults
    public let maxWorkers: Int
    public var workers: Int
    public var schedule: VolunteerSchedule
    public private(set) var status: GuildStatus?
    public private(set) var error: String?
    var isBlocked: @MainActor () -> Bool = { false }
    @ObservationIgnored private let polling = OSAllocatedUnfairLock<Task<Void, Never>?>(initialState: nil)
    #if os(iOS)
    @ObservationIgnored private let previousIdleTimer = OSAllocatedUnfairLock<Bool?>(initialState: nil)
    #endif

    public init(
        availableWorkers: Int = EngineInfo.availableWorkers,
        defaults: UserDefaults = .standard,
        command: (@Sendable (Data) throws -> Data)? = nil
    ) {
        self.maxWorkers = min(1024, max(1, availableWorkers))
        self.defaults = defaults
        self.command = command ?? ClusterRequest.engineCommand
        self.workers = VolunteerSchedulePersistence.loadWorkers(ceiling: self.maxWorkers, defaults: defaults)
        self.schedule = VolunteerSchedulePersistence.load(defaults: defaults)
    }

    deinit {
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

    public var isActive: Bool { status != nil }
    public var canStart: Bool {
        status == nil && !isBlocked() && schedule.isValid && (1...maxWorkers).contains(workers)
    }

    public func setWorkers(_ count: Int) {
        let clamped = min(maxWorkers, max(1, count))
        guard clamped != workers else { return }
        workers = clamped
        VolunteerSchedulePersistence.saveWorkers(clamped, ceiling: maxWorkers, defaults: defaults)
        if status != nil {
            update(ClusterRequest(type: "guildConfigure", workers: clamped))
        }
    }

    public func setSchedule(_ next: VolunteerSchedule) {
        schedule = next
        guard next.isValid else { return }
        let clean = next.canonicalized()
        schedule = clean
        VolunteerSchedulePersistence.save(clean, defaults: defaults)
        if status != nil {
            update(ClusterRequest(type: "guildConfigure", schedule: clean))
        }
    }

    public func start(origin: String? = nil) {
        guard canStart else { return }
        let clean = schedule.canonicalized()
        schedule = clean
        VolunteerSchedulePersistence.save(clean, defaults: defaults)
        VolunteerSchedulePersistence.saveWorkers(workers, ceiling: maxWorkers, defaults: defaults)
        error = nil
        update(ClusterRequest(type: "guildStart", origin: origin, workers: workers, schedule: clean))
    }

    public func poll() {
        guard status != nil else { return }
        update(ClusterRequest(type: "guildStatus"))
    }

    public func stop() {
        error = nil
        guard status != nil else { return }
        do {
            _ = try command(JSONEncoder().encode(ClusterRequest(type: "guildStop")))
            stopPolling()
            status = nil
        } catch {
            self.error = "Couldn’t confirm that Seed Guild volunteering stopped. Try again."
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
            let current = app.isIdleTimerDisabled
            let alreadySet = previousIdleTimer.withLock { previous -> Bool in
                if previous != nil { return true }
                previous = current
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
            let next = try JSONDecoder().decode(GuildStatus.self, from: data)
            error = next.error
            if next.isActive {
                status = next
                startPollingIfNeeded()
            } else {
                stopPolling()
                status = nil
                if next.state == .error && error == nil {
                    error = "Disconnected from Seed Guild."
                }
            }
        } catch {
            self.error = "Couldn’t read the Seed Guild status. Try again."
            _ = try? command(JSONEncoder().encode(ClusterRequest(type: "guildStop")))
            stopPolling()
            status = nil
        }
    }
}
