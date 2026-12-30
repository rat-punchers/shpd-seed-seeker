// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import Observation
import os

/// One session for the app, shared by every Finder window and Environments.
/// The engine attaches an active controller to ordinary search sessions.
@MainActor @Observable
public final class ClusterSession {
    enum Role { case control, help }

    let helper: ClusterHelper
    private let command: (Data) throws -> Data
    private var pending: ClusterLink?
    private(set) var role: Role = .control
    private(set) var status: ClusterControllerStatus?
    private(set) var error: String?
    private(set) var errorIsExternal = false
    var hostAddress = ""
    var hostPortText = "46003"
    private var isPanelOpen = false
    private var requestedAt: ContinuousClock.Instant?
    private var connectionLost = false
    @ObservationIgnored private let polling = OSAllocatedUnfairLock<Task<Void, Never>?>(initialState: nil)

    // Rust chooses the backend at each native open. Keep the same role for
    // the whole Finder operation, including verification and session changes.
    private var localFinders: [SearchController] = []
    private(set) var distributedFinder: SearchController?
    var hasFinders: Bool { !localFinders.isEmpty || distributedFinder != nil }
    var controlsSearch: Bool { distributedFinder != nil || status?.searching == true }

    func beginSearch(_ finder: SearchController) {
        if status == nil { localFinders.append(finder) }
        else { distributedFinder = finder }
    }

    func endSearch(_ finder: SearchController) {
        if distributedFinder === finder { distributedFinder = nil }
        else { localFinders.removeAll { $0 === finder } }
    }

    /// Catch a lost controller before opening a traversal, even if verification
    /// or a previous session ended just before the next one-second poll.
    func confirmController() -> Bool {
        status != nil && update(ClusterRequest(type: "controller")) && status != nil
    }

    public convenience init(deviceName: String) {
        self.init(deviceName: deviceName, command: ClusterRequest.engineCommand)
    }

    init(deviceName: String, command: @escaping (Data) throws -> Data) {
        helper = ClusterHelper(name: deviceName, command: command)
        self.command = command
        helper.isBlocked = { [weak self] in
            guard let self else { return false }
            return self.hasFinders || self.status != nil
        }
    }

    deinit {
        polling.withLock {
            $0?.cancel()
            $0 = nil
        }
    }

    var canChangeRole: Bool { status == nil && helper.status == nil && distributedFinder == nil }
    var canConnect: Bool { role == .control && canChangeRole && !hasFinders && pending != nil }
    var validHostAddress: Bool { !trimmedHostAddress.isEmpty }
    var parsedHostPort: UInt16? {
        let trimmed = hostPortText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, trimmed.allSatisfy({ $0 >= "0" && $0 <= "9" }),
              let port = UInt16(trimmed), port > 0 else { return nil }
        return port
    }
    var validHostPort: Bool { parsedHostPort != nil }
    var canStartHosting: Bool {
        role == .control && canChangeRole && !hasFinders && validHostAddress && validHostPort
    }
    private var trimmedHostAddress: String { hostAddress.trimmingCharacters(in: .whitespacesAndNewlines) }
    var origin: String? { pending?.origin ?? ClusterLink.sanitizedOrigin(status?.origin) }
    var online: Bool { status?.state == .online }
    public var isDistributed: Bool { distributedFinder != nil || status != nil }
    public var isDisconnected: Bool { connectionLost }

    var requestingInvite: Bool { requestedAt != nil }

    public var finderTitle: String? {
        if connectionLost { return "Environments · Disconnected" }
        guard let status else { return nil }
        return "Environments · \(status.finderSummary)"
    }

    func select(_ role: Role) {
        guard canChangeRole, role != self.role else { return }
        pending = nil
        error = nil
        errorIsExternal = false
        helper.stop()
        connectionLost = false
        self.role = role
        if isPanelOpen && role == .control { suggestHostIfNeeded() }
    }

    func openPanel() {
        isPanelOpen = true
        guard helper.status == nil else { return }
        refresh()
        suggestHostIfNeeded()
    }

    func closePanel() {
        isPanelOpen = false
        pending = nil
        helper.stop()
        if status == nil {
            if connectionLost || error != nil {
                _ = try? command(JSONEncoder().encode(ClusterRequest(type: "disconnect")))
            }
            connectionLost = false
            error = nil
            errorIsExternal = false
        }
    }

    func suggestHostIfNeeded() {
        guard status == nil, helper.status == nil, role == .control, trimmedHostAddress.isEmpty else { return }
        if let data = try? command(JSONEncoder().encode(ClusterRequest(type: "suggestHost"))),
           let suggestion = try? JSONDecoder().decode(ClusterHostSuggestion.self, from: data) {
            let suggested = suggestion.host.trimmingCharacters(in: .whitespacesAndNewlines)
            hostAddress = suggested.isEmpty ? "127.0.0.1" : suggested
            if suggestion.port > 0,
               hostPortText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || hostPortText == "46003" {
                hostPortText = String(suggestion.port)
            }
        } else {
            hostAddress = "127.0.0.1"
        }
    }

    func startHosting() {
        guard canStartHosting, let port = parsedHostPort else { return }
        pending = nil
        connectionLost = false
        errorIsExternal = false
        update(ClusterRequest(type: "host", host: trimmedHostAddress, port: port))
    }

    func paste(_ text: String) {
        guard role == .control, canChangeRole else { return }
        connectionLost = false
        pending = ClusterLink(text, kind: .host)
        error = pending == nil ? "Paste the private controller link printed by your host." : nil
        errorIsExternal = pending == nil
    }

    func connect() {
        guard canConnect, let pending else { return }
        self.pending = nil
        errorIsExternal = true
        update(ClusterRequest(type: "control", link: pending.value))
    }

    func refresh() {
        guard helper.status == nil else { return }
        update(ClusterRequest(type: "controller"))
    }

    func invite() {
        guard online, !requestingInvite, invitation == nil else { return }
        requestedAt = .now
        update(ClusterRequest(type: "invite"))
    }

    var invitation: ClusterControllerStatus.Invitation? {
        guard online, let invite = status?.invite, invite.expiration > Date.now else { return nil }
        return invite
    }

    func copyInvitation(to pasteboard: (String, Date) -> Bool) -> Bool {
        guard let previous = invitation else { return false }
        // A helper can claim the invitation between the last poll and Copy.
        guard update(ClusterRequest(type: "controller")),
              let invite = invitation, invite.link == previous.link,
              let link = ClusterLink(invite.link, kind: .join) else { return false }
        return pasteboard(link.value, invite.expiration)
    }

    func revoke() {
        guard invitation != nil else { return }
        update(ClusterRequest(type: "revoke"))
    }

    func setLocal(_ enabled: Bool) {
        guard status != nil else { return }
        update(ClusterRequest(type: "local", enabled: enabled))
    }

    func configure(id: String, name: String, workers: Int, enabled: Bool) {
        guard online, let peer = status?.peers.first(where: { $0.id == id }),
              let name = ClusterDeviceName.validated(name),
              workers > 0, workers <= peer.capacity else { return }
        update(ClusterRequest(type: "configure", id: id, name: name, workers: workers, enabled: enabled))
    }

    func forget(id: String) {
        guard online, status?.peers.contains(where: { $0.id == id }) == true else { return }
        update(ClusterRequest(type: "forget", id: id))
    }

    func disconnect() {
        guard status != nil else { return }
        distributedFinder?.cancel()
        update(ClusterRequest(type: "disconnect"))
    }

    /// UIKit also releases any continued-processing request for this run.
    @discardableResult
    public func enterBackground() -> Bool {
        closePanel()
        let searching = controlsSearch
        disconnect()
        return searching
    }

    public func shutdown() {
        pending = nil
        reset()
        connectionLost = false
        // Shutdown closes both roles and lets any pending leave reach the host.
        helper.shutdown()
    }

    private func reset() {
        // Keep ownership until the cancelled operation has drained. A new
        // connection must never inherit a session still opening on a worker.
        distributedFinder?.cancel()
        polling.withLock {
            $0?.cancel()
            $0 = nil
        }
        status = nil
        requestedAt = nil
    }

    @discardableResult
    private func update(_ request: ClusterRequest) -> Bool {
        do {
            let data = try command(JSONEncoder().encode(request))
            let next = try JSONDecoder().decode(ClusterControllerStatus.self, from: data)
            error = next.error
            guard next.isActive else {
                if next.state == .error, let previous = status {
                    errorIsExternal = !previous.hosting
                }
                connectionLost = next.state == .error && (status != nil || connectionLost)
                reset()
                if next.state == .error && error == nil { error = "The controller disconnected." }
                return true
            }

            connectionLost = false
            errorIsExternal = false
            role = .control
            status = next
            if !online || invitation != nil || error != nil
                || requestedAt.map({ $0.duration(to: .now) > .seconds(10) }) == true {
                requestedAt = nil
            }
            if polling.withLock({ $0 == nil }) {
                let task = Task { [weak self] in
                    while !Task.isCancelled {
                        do { try await Task.sleep(for: .seconds(1)) } catch { return }
                        guard let self else { return }
                        self.refresh()
                    }
                }
                polling.withLock { $0 = task }
            }
            return true
        } catch {
            // Even a malformed first reply can follow a successful connection.
            if request.type == "control" || request.type == "host" {
                _ = try? command(JSONEncoder().encode(ClusterRequest(type: "disconnect")))
            }
            requestedAt = nil
            self.error = "Couldn’t read the controller status. Try again."
            return false
        }
    }
}
