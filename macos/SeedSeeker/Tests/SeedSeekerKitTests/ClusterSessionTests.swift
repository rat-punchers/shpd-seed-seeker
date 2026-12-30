// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import XCTest
@testable import SeedSeekerKit

/// Fixtures shared by the Swift package and the iOS background lifecycle tests.
final class ClusterCommands: @unchecked Sendable {
    let host = "http://10.0.0.8:46003/#host=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    let address = "10.0.0.8:46003"
    private let lock = NSLock()
    private var _requests: [[String: Any]] = []
    private var _state = "idle"
    private var _hosting = false
    private var _searching = false
    private var _waiting = false
    private var _corrupt = false
    private var _offline = false
    private var _local = true
    private var _peerEnabled = true
    private var _origin = "http://10.0.0.8:46003"
    private var _suggestedHost = "192.168.1.20"
    private var _errorMessage = "Another controller connected."
    private var _discoveredHosts: [ClusterDiscoveredHost] = []

    var requests: [[String: Any]] { lock.withLock { _requests } }
    var types: [String] { lock.withLock { _requests.compactMap { $0["type"] as? String } } }
    var state: String { get { lock.withLock { _state } } set { lock.withLock { _state = newValue } } }
    var hosting: Bool { get { lock.withLock { _hosting } } set { lock.withLock { _hosting = newValue } } }
    var searching: Bool { get { lock.withLock { _searching } } set { lock.withLock { _searching = newValue } } }
    var waiting: Bool { get { lock.withLock { _waiting } } set { lock.withLock { _waiting = newValue } } }
    var corrupt: Bool { get { lock.withLock { _corrupt } } set { lock.withLock { _corrupt = newValue } } }
    var offline: Bool { get { lock.withLock { _offline } } set { lock.withLock { _offline = newValue } } }
    var local: Bool { get { lock.withLock { _local } } set { lock.withLock { _local = newValue } } }
    var peerEnabled: Bool { get { lock.withLock { _peerEnabled } } set { lock.withLock { _peerEnabled = newValue } } }
    var origin: String { get { lock.withLock { _origin } } set { lock.withLock { _origin = newValue } } }
    var suggestedHost: String { get { lock.withLock { _suggestedHost } } set { lock.withLock { _suggestedHost = newValue } } }
    var errorMessage: String { get { lock.withLock { _errorMessage } } set { lock.withLock { _errorMessage = newValue } } }
    var discoveredHosts: [ClusterDiscoveredHost] { get { lock.withLock { _discoveredHosts } } set { lock.withLock { _discoveredHosts = newValue } } }

    func send(_ data: Data) throws -> Data {
        guard let request = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw CocoaError(.coderInvalidValue)
        }
        return lock.withLock {
            _requests.append(request)
            switch request["type"] as? String {
            case "discover":
                let entries = _discoveredHosts.map { host in
                    "{\"name\":\"\(host.name)\",\"origin\":\"\(host.origin)\",\"source\":\"\(host.source)\",\"peers\":\(host.peers),\"compatible\":\(host.compatible)}"
                }.joined(separator: ",")
                return Data("{\"hosts\":[\(entries)]}".utf8)
            case "shutdown", "disconnect":
                _state = "idle"
                _hosting = false
            case "join", "leave", "status":
                return Data("""
                {"state":"ready","name":"Desk","workers":1,"capacity":1,
                 "tested":0,"matches":0,"active":0,"rate":0,"error":null}
                """.utf8)
            case "control":
                _state = "connecting"
                _hosting = false
            case "host":
                if _state != "error" {
                    _state = "connecting"
                    _hosting = true
                    let requestedHost = request["host"] as? String
                    let resolvedHost = (requestedHost == nil || requestedHost == "0.0.0.0")
                        ? _suggestedHost : requestedHost!
                    let port = (request["port"] as? Int) ?? 46003
                    _origin = "http://\(resolvedHost):\(port)"
                }
            default: break
            }
            if _corrupt { return Data() }
            let error = _state == "error" ? "\"\(_errorMessage)\"" : "null"
            return Data("""
            {"state":"\(_state)","hosting":\(_hosting),"origin":"\(_origin)","error":\(error),
             "local":\(_local),"searching":\(_searching),"waiting":\(_waiting),
             "tested":18446744073709551615,"matches":3,"rate":420.5,
             "localTested":500,"localMatches":1,"localRate":120.5,
             "peers":[{"id":"opaque:1","kind":"native","name":"Desk","workers":1,"capacity":3,
                 "enabled":\(_peerEnabled),"online":\(!_offline),"active":1,"tested":1000,
                 "matches":2,"rate":300.0,"error":null}]}
            """.utf8)
        }
    }
}

@MainActor
final class ClusterSessionTests: XCTestCase {
    private let commands = ClusterCommands()

    func testPasteShowsOnlyOriginAndRequiresSeparateConsent() async {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        let oldJoinLink = "http://10.0.0.8:46003/join#join=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
        for invalid in [
            oldJoinLink, "https://user:password@desk/\(commands.host.suffix(38))",
            commands.host.replacingOccurrences(of: "/#", with: "/?query=#"),
            commands.host.replacingOccurrences(of: "/#", with: "/join#"),
            commands.host.replacingOccurrences(of: "http", with: "file"),
            commands.host.replacingOccurrences(of: "10.0.0.8", with: "bad%23name"),
            "https://desk/#host=", commands.host + "&more=1"
        ] {
            session.paste(commands.host)
            session.paste(invalid)
            XCTAssertFalse(session.canConnect)
            XCTAssertNil(session.origin)
            XCTAssertNotNil(session.error)
            session.connect()
        }
        session.paste(" \n\(commands.host)  ")
        XCTAssertEqual(session.origin, "http://10.0.0.8:46003")
        XCTAssertTrue(session.canConnect)
        session.closePanel()
        session.connect()
        XCTAssertTrue(commands.types.isEmpty)
        session.paste(commands.host)
        session.connect()
        session.connect()
        XCTAssertEqual(commands.requests.first as? [String: String], ["type": "control", "link": commands.host])
        XCTAssertEqual(commands.types, ["control"])
        XCTAssertFalse(session.canConnect)
        commands.origin = commands.host
        session.refresh()
        XCTAssertNil(session.origin)
        session.shutdown()
        XCTAssertEqual(commands.types.last, "shutdown")
        XCTAssertNil(session.finderTitle)
    }

    func testPollingOutlivesPanelWhileRoleStaysLocked() async throws {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        session.openPanel()
        session.paste(commands.host)
        session.connect()
        session.closePanel()
        XCTAssertEqual(commands.types, ["controller", "control"])
        XCTAssertEqual(session.status?.state, .connecting)
        session.select(.help)
        XCTAssertEqual(session.role, .control)
        commands.state = "online"
        commands.searching = true
        try await waitUntil("controller poll while panel is closed") { session.online }
        XCTAssertEqual(session.finderTitle, "Environments · Searching together · 1 helper")
        let status = try XCTUnwrap(session.status)
        XCTAssertEqual(status.tested, .max)
        XCTAssertEqual(status.matches, 3)
        XCTAssertEqual(status.rate, 420.5)
        XCTAssertEqual(status.localRate, 120.5)
        XCTAssertEqual(status.localTested, 500)
        XCTAssertEqual(status.localMatches, 1)
        XCTAssertEqual(status.peers.first?.rate, 300)
        XCTAssertEqual(status.peers.first?.tested, 1_000)
        XCTAssertEqual(status.peers.first?.matches, 2)
        commands.waiting = true
        session.openPanel()
        XCTAssertEqual(session.finderTitle, "Environments · Waiting for workers")
        commands.state = "reconnecting"
        session.refresh()
        XCTAssertFalse(session.canChangeRole)
        commands.state = "error"
        session.refresh()
        XCTAssertEqual(session.finderTitle, "Environments · Disconnected")
        XCTAssertEqual(session.error, "Another controller connected.")
        session.closePanel()
        XCTAssertNil(session.finderTitle)
        XCTAssertTrue(session.canChangeRole)
        XCTAssertFalse(session.canConnect)
    }

    func testSwitchingToHelpOrOpeningPanelInHelpTriggersDiscovery() async throws {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        commands.discoveredHosts = [
            ClusterDiscoveredHost(name: "Desk", origin: "http://192.168.1.20:46003",
                                  source: "lan", peers: 1, compatible: true)
        ]
        session.openPanel()
        XCTAssertEqual(commands.types, ["controller"])

        session.select(.help)
        try await waitUntil("discovery populates hosts") { session.helper.discovered.count == 1 }
        XCTAssertEqual(session.helper.discovered.first?.name, "Desk")
        XCTAssertEqual(commands.types.filter { $0 == "discover" }.count, 1)

        session.closePanel()
        session.openPanel()
        try await waitUntil("reopening panel in help triggers discovery") {
            self.commands.types.filter { $0 == "discover" }.count == 2
        }
        session.shutdown()
    }

    func testLocalAndOfflinePeerControlsSendCompleteValidatedSettings() async throws {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        commands.state = "online"
        commands.offline = true
        session.openPanel()
        session.setLocal(false)
        XCTAssertEqual(commands.requests.last as NSDictionary?, ["type": "local", "enabled": false])
        let peer = try XCTUnwrap(session.status?.peers.first)
        XCTAssertEqual(peer.activity, "Offline")
        for workers in [0, 4] {
            session.configure(id: peer.id, name: "Other", workers: workers, enabled: false)
        }
        for name in ["\n", "A\tB", String(repeating: "🌱", count: 21)] {
            session.configure(id: peer.id, name: name, workers: 2, enabled: false)
        }
        session.configure(id: "missing", name: "Desk", workers: 1, enabled: true)
        XCTAssertEqual(commands.types, ["controller", "local"])
        session.configure(id: peer.id, name: "  Desktop ", workers: 2, enabled: false)
        XCTAssertEqual(commands.requests.last as NSDictionary?, [
            "type": "configure", "id": "opaque:1", "name": "Desktop", "workers": 2, "enabled": false,
        ])
        session.forget(id: peer.id)
        XCTAssertEqual(commands.requests.last as? [String: String], ["type": "forget", "id": "opaque:1"])
        XCTAssertFalse(session.enterBackground())
        XCTAssertNil(session.finderTitle)
        XCTAssertTrue(session.canChangeRole)
    }

    func testChangingRolesDiscardsPendingLinkAndClosingPanelKeepsActiveHelper() async {
        let session = ClusterSession(deviceName: "iPad", command: commands.send)
        session.paste(commands.host)
        session.select(.help)
        session.select(.control)
        XCTAssertFalse(session.canConnect)
        session.select(.help)
        session.helper.address = commands.address
        session.helper.join()
        session.select(.control); session.paste(commands.host); session.connect()
        XCTAssertEqual(session.role, .help); XCTAssertFalse(session.canChangeRole)
        // Closing Environments must not kill an active helper; backgrounding still stops it.
        session.closePanel()
        XCTAssertNotNil(session.helper.status)
        XCTAssertEqual(commands.types, ["join"])
        XCTAssertFalse(session.enterBackground())
        XCTAssertNil(session.helper.status)
        XCTAssertEqual(commands.types, ["join", "leave"])
        session.shutdown()
        XCTAssertEqual(commands.types.last, "shutdown")
    }

    func testUnreadableConnectResponseDisconnectsAndClearsPrivateLink() async {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        session.paste(commands.host)
        commands.corrupt = true
        session.connect()
        XCTAssertEqual(commands.types, ["control", "disconnect"])
        XCTAssertNil(session.origin)
        XCTAssertFalse(session.canConnect)
        XCTAssertNotNil(session.error)
    }

    func testClosingPanelAfterErrorClearsControllerErrorInEngine() async {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        commands.state = "online"
        session.openPanel()
        commands.state = "error"
        session.refresh()
        XCTAssertTrue(session.isDisconnected)
        XCTAssertEqual(session.finderTitle, "Environments · Disconnected")
        XCTAssertEqual(session.error, "Another controller connected.")

        session.closePanel()
        XCTAssertEqual(commands.types.last, "disconnect")
        XCTAssertFalse(session.isDisconnected)
        XCTAssertNil(session.finderTitle)
        XCTAssertNil(session.error)

        session.openPanel()
        XCTAssertNil(session.error)
        commands.state = "error"
        session.refresh()
        XCTAssertFalse(session.isDisconnected)
        session.closePanel()
        XCTAssertEqual(commands.types.last, "disconnect")
        XCTAssertNil(session.error)
    }

    func testDeinitCancelsPollingTaskImmediately() async throws {
        var session: ClusterSession? = ClusterSession(deviceName: "Mac", command: commands.send)
        commands.state = "online"
        session?.openPanel()
        let countBeforeDeinit = commands.types.count
        session = nil
        try await Task.sleep(for: .milliseconds(1_250))
        XCTAssertEqual(commands.types.count, countBeforeDeinit)
    }
}
