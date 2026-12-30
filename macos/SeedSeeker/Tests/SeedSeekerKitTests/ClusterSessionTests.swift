// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import XCTest
@testable import SeedSeekerKit

/// Fixtures shared by the Swift package and the iOS background lifecycle tests.
@MainActor
final class ClusterCommands {
    let host = "http://10.0.0.8:46003/#host=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    let link = "http://10.0.0.8:46003/join#join=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
    var requests: [[String: Any]] = []
    var types: [String] { requests.compactMap { $0["type"] as? String } }
    var state = "idle"
    var hosting = false
    var omitHosting = false
    var searching = false
    var waiting = false
    var expiry: UInt64?
    var corrupt = false
    var suggestCorrupt = false
    var offline = false
    var local = true
    var peerEnabled = true
    var origin = "http://10.0.0.8:46003"
    var suggestedHost = "192.168.1.20"
    var suggestedPort: UInt16 = 46003
    var errorMessage = "Another controller connected."

    func send(_ data: Data) throws -> Data {
        let request = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
        requests.append(request)
        switch request["type"] as? String {
        case "suggestHost":
            if suggestCorrupt { return Data() }
            return Data("""
            {"host":"\(suggestedHost)","port":\(suggestedPort)}
            """.utf8)
        case "shutdown", "disconnect":
            state = "idle"
            hosting = false
        case "join", "leave", "status":
            return Data("""
            {"state":"ready","name":"Desk","workers":1,"capacity":1,
             "tested":0,"matches":0,"active":0,"rate":0,"error":null}
            """.utf8)
        case "control":
            state = "connecting"
            hosting = false
        case "host":
            if state != "error" {
                state = "connecting"
                hosting = true
                if let h = request["host"] as? String, let p = request["port"] as? Int {
                    origin = "http://\(h):\(p)"
                }
            }
        default: break
        }
        if corrupt { return Data() }
        let invitation = expiry.map { """
            {"link":"\(link)","expiresAt":\($0)}
            """ } ?? "null"
        let error = state == "error" ? "\"\(errorMessage)\"" : "null"
        let hostingField = omitHosting ? "" : "\"hosting\":\(hosting),"
        return Data("""
        {"state":"\(state)",\(hostingField)"origin":"\(origin)","error":\(error),
         "local":\(local),"searching":\(searching),"waiting":\(waiting),
         "tested":18446744073709551615,"matches":3,"rate":420.5,
         "localTested":500,"localMatches":1,"localRate":120.5,
         "invite":\(invitation),
         "peers":[{"id":"opaque:1","kind":"native","name":"Desk","workers":1,"capacity":3,
             "enabled":\(peerEnabled),"online":\(!offline),"active":1,"tested":1000,
             "matches":2,"rate":300.0,"error":null}]}
        """.utf8)
    }
}

@MainActor
final class ClusterSessionTests: XCTestCase {
    private let commands = ClusterCommands()

    func testPasteShowsOnlyOriginAndRequiresSeparateConsent() async {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        for invalid in [
            commands.link, "https://user:password@desk/\(commands.host.suffix(38))",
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
        XCTAssertEqual(commands.types, ["controller", "suggestHost", "control"])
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

    func testInvitationArrivesAfterCommandAndExpiresOrIsUsedBeforeCopy() async {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        commands.state = "online"
        session.openPanel()
        session.invite()
        session.invite()
        XCTAssertEqual(commands.types, ["controller", "invite"])
        XCTAssertTrue(session.requestingInvite)
        XCTAssertFalse(session.copyInvitation { _, _ in XCTFail(); return true })
        commands.expiry = 4_102_444_800_000
        session.refresh()
        XCTAssertFalse(session.requestingInvite)
        XCTAssertTrue(session.copyInvitation { link, expiration in
            XCTAssertEqual(link, self.commands.link)
            XCTAssertEqual(expiration.timeIntervalSince1970, 4_102_444_800)
            return true
        })
        commands.expiry = nil
        XCTAssertFalse(session.copyInvitation { _, _ in XCTFail(); return true })
        commands.expiry = 1
        session.refresh()
        XCTAssertNil(session.invitation)
        commands.expiry = 4_102_444_800_000
        session.refresh()
        session.revoke()
        XCTAssertEqual(commands.requests.last as? [String: String], ["type": "revoke"])
        session.disconnect()
        XCTAssertEqual(commands.types.last, "disconnect")
        XCTAssertNil(session.invitation)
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

    func testChangingRolesDiscardsPendingLinksAndHelpingEndsWithPanel() async {
        let session = ClusterSession(deviceName: "iPad", command: commands.send)
        session.paste(commands.host)
        session.select(.help)
        session.helper.paste(commands.link)
        session.select(.control)
        XCTAssertFalse(session.canConnect)
        XCTAssertFalse(session.helper.canJoin)
        session.select(.help)
        session.helper.paste(commands.link)
        session.helper.join()
        session.select(.control)
        session.paste(commands.host)
        session.connect()
        XCTAssertEqual(session.role, .help)
        XCTAssertFalse(session.canChangeRole)
        session.closePanel()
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
        XCTAssertFalse(session.isDisconnected)
        XCTAssertNil(session.finderTitle)
        XCTAssertNil(session.error)

        // An error without a prior active connection (e.g. connect rejected)
        // must also clear Rust state on panel close.
        commands.state = "error"
        session.refresh()
        XCTAssertFalse(session.isDisconnected)
        XCTAssertEqual(session.error, "Another controller connected.")
        session.closePanel()
        XCTAssertEqual(commands.types.last, "disconnect")
        XCTAssertNil(session.error)
        session.openPanel()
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
