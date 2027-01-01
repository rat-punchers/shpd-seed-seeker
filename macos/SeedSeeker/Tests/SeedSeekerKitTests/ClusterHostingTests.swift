// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import XCTest
@testable import SeedSeekerKit

private actor LocalSearchProbe: SeedFinderEngine, SeedFinderSearchSession {
    private var stopped = false
    func startSearch(_ request: SearchRequest, workers: Int) async throws -> any SeedFinderSearchSession { self }
    func startResumedSearch(_ request: SearchRequest, resumeFrom: Int64, scanLen: Int64,
                            workers: Int) async throws -> any SeedFinderSearchSession { self }
    func filterSeeds(_ request: SearchRequest, seeds: [String]) async throws -> [String] { seeds }
    func scoutSeed(_ seed: String, challenges: Int) async throws -> ScoutWorld {
        throw SeedFinderEngineError.invalidArgument
    }
    func poll(_ maximum: Int) async throws -> [SeedResult] { [] }
    func status() async throws -> SearchStatus {
        SearchStatus(state: stopped ? .cancelled : .running, scannedSeeds: 10, totalSeeds: 100,
                     errorCode: 0, matchProbability: 0.01)
    }
    func resumeHint() async throws -> ResumeHint { ResumeHint(position: 10, remaining: 90) }
    func gpuStatus() async -> GpuStatus { .off }
    func cancel() async { stopped = true }
    func close() async {}
}

@MainActor
final class ClusterHostingTests: XCTestCase {
    private let commands = ClusterCommands()

    func testControllerStatusDecodesExplicitAndOmittedHosting() throws {
        let base = """
        "origin":"http://192.168.1.20:46003","error":null,"local":true,"searching":false,
        "waiting":false,"tested":0,"matches":0,"rate":0,"localTested":0,"localMatches":0,
        "localRate":0,"peers":[]
        """
        let hostingOnline = try JSONDecoder().decode(
            ClusterControllerStatus.self,
            from: Data("{\"state\":\"online\",\"hosting\":true,\(base)}".utf8)
        )
        XCTAssertTrue(hostingOnline.hosting)
        XCTAssertEqual(hostingOnline.title, "Hosting")

        let hostingStarting = try JSONDecoder().decode(
            ClusterControllerStatus.self,
            from: Data("{\"state\":\"connecting\",\"hosting\":true,\(base)}".utf8)
        )
        XCTAssertTrue(hostingStarting.hosting)
        XCTAssertEqual(hostingStarting.title, "Starting host…")

        let omitted = try JSONDecoder().decode(
            ClusterControllerStatus.self,
            from: Data("{\"state\":\"online\",\(base)}".utf8)
        )
        XCTAssertFalse(omitted.hosting)
        XCTAssertEqual(omitted.title, "Connected")
    }

    func testHostDefaultsToBroadcastAndBlankAddressBindsAllInterfaces() {
        let session = ClusterSession(deviceName: "Desk Mac", command: commands.send)
        XCTAssertEqual(session.hostAddress, "0.0.0.0")
        XCTAssertEqual(session.hostPortText, "46003")
        XCTAssertTrue(session.canStartHosting)

        commands.suggestedHost = "100.64.12.34"
        session.startHosting()
        XCTAssertEqual(commands.requests.last as NSDictionary?, [
            "type": "host", "host": "0.0.0.0", "port": 46003, "name": "Desk Mac",
        ])
        XCTAssertEqual(session.origin, "http://100.64.12.34:46003")
        session.disconnect()

        session.hostAddress = "   "
        XCTAssertTrue(session.canStartHosting)
        session.startHosting()
        XCTAssertEqual(commands.requests.last as NSDictionary?, [
            "type": "host", "port": 46003, "name": "Desk Mac",
        ])
        XCTAssertEqual(session.origin, "http://100.64.12.34:46003")
        session.shutdown()
    }

    #if os(macOS)
    func testHelperGuidanceUsesReportedAddressForExplicitAndWildcardBinds() throws {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        defer { session.shutdown() }
        commands.suggestedHost = "127.0.0.1"
        for (address, loopback) in [("127.42.0.9", true), ("0.0.0.0", true), ("", true),
                                    ("192.168.1.20", false), ("100.64.12.34", false)] {
            session.hostAddress = address
            session.startHosting()
            let guidance = try XCTUnwrap(session.status).helperGuidance
            XCTAssertEqual(guidance.contains("only on this Mac"), loopback, address)
            XCTAssertEqual(guidance.contains("Environments → Help"), !loopback, address)
            session.disconnect()
        }
    }
    #endif

    func testStartHostingSendsHostCommandAndPollsToOnlineHosting() async throws {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        session.openPanel()
        session.hostAddress = " 192.168.1.20 "
        session.hostPortText = " 46010 "
        XCTAssertTrue(session.canStartHosting)

        session.startHosting()
        XCTAssertEqual(commands.requests.last as NSDictionary?, [
            "type": "host", "host": "192.168.1.20", "port": 46010, "name": "Mac",
        ])
        XCTAssertEqual(session.status?.state, .connecting)
        XCTAssertEqual(session.status?.hosting, true)
        XCTAssertEqual(session.origin, "http://192.168.1.20:46010")
        XCTAssertFalse(session.canStartHosting)
        XCTAssertFalse(session.canChangeRole)

        commands.state = "online"
        try await waitUntil("hosting polls to online") { session.online }
        XCTAssertEqual(session.status?.hosting, true)
        XCTAssertEqual(session.finderTitle, "Environments · Hosting · 1 helper")

        commands.offline = true
        session.refresh()
        XCTAssertEqual(session.finderTitle, "Environments · Hosting · 0 helpers")
        commands.offline = false
        commands.peerEnabled = false
        session.refresh()
        XCTAssertEqual(session.finderTitle, "Environments · Hosting · 1 helper")
        commands.peerEnabled = true

        session.disconnect()
        XCTAssertEqual(commands.types.last, "disconnect")
        XCTAssertNil(session.status)
        XCTAssertTrue(session.canStartHosting)
        session.shutdown()
    }

    func testStartHostingRejectsInvalidPortsActiveFindersAndHelping() async throws {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        session.hostAddress = "192.168.1.20"

        for invalidPort in ["", " ", "0", "65536", "-1", "abc", "+46003", "46003.0"] {
            session.hostPortText = invalidPort
            XCTAssertFalse(session.validHostPort, "port \(invalidPort) should be invalid")
            XCTAssertFalse(session.canStartHosting)
            session.startHosting()
        }
        session.hostPortText = "46003"
        XCTAssertTrue(commands.types.isEmpty)

        // Active local finder blocks hosting.
        let finder = SearchController(engine: LocalSearchProbe(), cluster: session)
        let query = SavedQuery(requirements: [try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand)])
        finder.start(try query.searchRequest())
        try await waitUntil("local finder starts") { session.hasFinders }
        XCTAssertFalse(session.canStartHosting)
        session.startHosting()
        XCTAssertTrue(commands.types.isEmpty)
        finder.cancel()
        await finder.waitUntilSettled()
        XCTAssertTrue(session.canStartHosting)

        // Helping blocks hosting.
        session.select(.help)
        session.helper.address = commands.address
        session.helper.join()
        XCTAssertFalse(session.canStartHosting)
        session.startHosting()
        XCTAssertEqual(commands.types, ["join"])
        session.closePanel()
        session.shutdown()
    }

    func testHostBindErrorAndUnreadableReply() {
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        session.hostAddress = "8.8.8.8"
        session.hostPortText = "46003"
        commands.state = "error"
        commands.errorMessage = "Choose a LAN, loopback or tailnet IPv4 address and a valid port."
        session.startHosting()
        XCTAssertNil(session.status)
        XCTAssertFalse(session.isDisconnected)
        XCTAssertFalse(session.errorIsExternal)
        XCTAssertEqual(session.error, "Choose a LAN, loopback or tailnet IPv4 address and a valid port.")

        // Corrupt host reply triggers disconnect cleanup.
        commands.state = "idle"
        commands.corrupt = true
        session.hostAddress = "127.0.0.1"
        session.startHosting()
        XCTAssertEqual(commands.types.suffix(2), ["host", "disconnect"])
        XCTAssertNil(session.status)
        XCTAssertNotNil(session.error)
    }

    func testActiveControllerErrorPreservesExternalVsHostedPlacement() {
        let external = ClusterSession(deviceName: "Mac", command: commands.send)
        external.paste(commands.host)
        external.connect()
        commands.state = "online"
        external.refresh()
        XCTAssertEqual(external.status?.hosting, false)
        XCTAssertFalse(external.errorIsExternal)

        commands.state = "error"
        commands.errorMessage = "Another controller connected."
        external.refresh()
        XCTAssertNil(external.status)
        XCTAssertTrue(external.isDisconnected)
        XCTAssertTrue(external.errorIsExternal)
        XCTAssertEqual(external.error, "Another controller connected.")
        external.shutdown()

        commands.state = "idle"
        let hosted = ClusterSession(deviceName: "Mac", command: commands.send)
        hosted.hostAddress = "192.168.1.20"
        hosted.hostPortText = "46003"
        hosted.startHosting()
        commands.state = "online"
        hosted.refresh()
        XCTAssertEqual(hosted.status?.hosting, true)
        XCTAssertFalse(hosted.errorIsExternal)

        commands.state = "error"
        commands.errorMessage = "Host listener stopped."
        hosted.refresh()
        XCTAssertNil(hosted.status)
        XCTAssertTrue(hosted.isDisconnected)
        XCTAssertFalse(hosted.errorIsExternal)
        XCTAssertEqual(hosted.error, "Host listener stopped.")
        hosted.shutdown()
    }
}
