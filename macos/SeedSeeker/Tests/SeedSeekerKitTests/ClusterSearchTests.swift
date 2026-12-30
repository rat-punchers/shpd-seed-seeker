// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import XCTest
@testable import SeedSeekerKit

/// A controllable native session. A capped scan can pause in close(), the
/// interval after accepting a safe resume hint but before opening its successor.
private actor FinderProbe: SeedFinderEngine, SeedFinderSearchSession {
    let capped: Bool
    private var closing: CheckedContinuation<Void, Never>?
    private var stopped = false
    private(set) var opens = 0
    private(set) var polls = 0
    var betweenSessions: Bool { closing != nil }

    init(capped: Bool = false) { self.capped = capped }

    func startSearch(_ request: SearchRequest, workers: Int) async throws -> any SeedFinderSearchSession {
        opens += 1
        return self
    }
    func startResumedSearch(_ request: SearchRequest, resumeFrom: Int64, scanLen: Int64,
                            workers: Int) async throws -> any SeedFinderSearchSession {
        opens += 1
        stopped = false
        return self
    }
    func filterSeeds(_ request: SearchRequest, seeds: [String]) async throws -> [String] {
        try await Task.sleep(for: .seconds(30))
        return seeds
    }
    func scoutSeed(_ seed: String, challenges: Int) async throws -> ScoutWorld {
        throw SeedFinderEngineError.invalidArgument
    }
    func poll(_ maximum: Int) async throws -> [SeedResult] {
        polls += 1
        return polls == 1 ? [SeedResult(seed: "AAA-AAA-AAA", matchedRequirements: 1, selectedTrinket: "mossy_clump")] : []
    }
    func status() async throws -> SearchStatus {
        SearchStatus(state: stopped ? .cancelled : (capped || opens > 1) ? .completed : .running,
                     scannedSeeds: 10, totalSeeds: 100, errorCode: 0, matchProbability: 0.02)
    }
    func resumeHint() async throws -> ResumeHint {
        if opens > 1 { return ResumeHint(position: 100, remaining: 0) }
        guard stopped || capped else { throw SeedFinderEngineError.invalidResponse }
        return ResumeHint(position: 10, remaining: 90)
    }
    func gpuStatus() async -> GpuStatus { .off }
    func cancel() async { stopped = true }
    func close() async {
        if capped && opens == 1 { await withCheckedContinuation { closing = $0 } }
    }
    func finishClosing() { closing?.resume(); closing = nil }
}

@MainActor
final class ClusterSearchTests: XCTestCase {
    private let commands = ClusterCommands()
    private func online() -> ClusterSession {
        let cluster = ClusterSession(deviceName: "Mac", command: commands.send)
        commands.state = "online"
        cluster.openPanel()
        return cluster
    }

    private func query() throws -> SavedQuery {
        SavedQuery(requirements: [try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand)])
    }

    func testCannotConnectUntilEveryLocalWindowFinishesIncludingVerification() async throws {
        let cluster = ClusterSession(deviceName: "Mac", command: commands.send)
        let first = SearchController(engine: FinderProbe(), cluster: cluster)
        let second = SearchController(engine: FinderProbe(), cluster: cluster)
        cluster.paste(commands.host)
        let query = try query()
        first.start(try query.searchRequest())
        XCTAssertTrue(first.isPreparing)
        cluster.connect()
        XCTAssertFalse(cluster.canConnect)
        second.loadImported(seeds: ["AAA-AAA-AAA"], query: query)
        second.start(try query.searchRequest())
        try await waitUntil("verification in the other window") { second.refineProgress != nil }
        first.cancel()
        await first.waitUntilSettled()
        cluster.connect()
        XCTAssertTrue(commands.types.isEmpty)
        second.cancel()
        await second.waitUntilSettled()
        XCTAssertTrue(cluster.canConnect)
        cluster.connect()
        XCTAssertEqual(commands.types, ["control"])
        cluster.shutdown()
    }

    func testControllerLossDuringVerificationClearsIntentBeforeAnyNativeOpen() async throws {
        let cluster = online()
        let engine = FinderProbe()
        let finder = SearchController(engine: engine, cluster: cluster)
        let query = try query()
        finder.loadImported(seeds: ["AAA-AAA-AAA"], query: query)
        finder.start(try query.searchRequest())
        try await waitUntil("saved seed verification") { finder.refineProgress != nil }
        XCTAssertEqual(cluster.status?.searching, false)
        XCTAssertTrue(cluster.controlsSearch)
        commands.state = "error"
        cluster.refresh()
        XCTAssertFalse(finder.hasPendingSearch)
        finder.resumeInterrupted()
        await finder.waitUntilSettled()
        XCTAssertEqual(finder.state, .cancelled)
        let opens = await engine.opens
        XCTAssertEqual(opens, 0)
    }

    func testBackgroundStopsPreparingOwnerAndBlocksSecondDistributedWindow() async throws {
        let cluster = online()
        let engine = FinderProbe()
        let owner = SearchController(engine: engine, cluster: cluster)
        let other = SearchController(engine: engine, cluster: cluster)
        let request = try query().searchRequest()
        owner.start(request)
        other.start(request)
        XCTAssertFalse(other.isRunning)
        XCTAssertTrue(owner.isPreparing)
        XCTAssertTrue(cluster.enterBackground())
        XCTAssertFalse(owner.hasPendingSearch)
        owner.interrupt()
        owner.resumeInterrupted()
        await owner.waitUntilSettled()
        let opens = await engine.opens
        XCTAssertEqual(opens, 0)
        XCTAssertTrue(other.canStart)
        XCTAssertEqual(owner.state, .cancelled)
        XCTAssertEqual(commands.types.last, "disconnect")
    }

    func testDistributedCheckpointPersistsRecipesWithoutRestartAndRateFollowsWorkers() async throws {
        let cluster = online()
        commands.searching = true
        let url = URL.temporaryDirectory.appendingPathComponent(UUID().uuidString).appendingPathComponent("search.json")
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let engine = FinderProbe()
        let finder = SearchController(engine: engine, checkpointURL: url, checkpointInterval: .zero, cluster: cluster)
        finder.start(try query().searchRequest())
        try await waitUntil("two polls of the same distributed scan") { await engine.polls >= 2 }
        XCTAssertTrue(finder.isRunning)
        XCTAssertEqual(finder.seedsPerSecond, 420.5)
        commands.waiting = true
        cluster.refresh()
        XCTAssertEqual(finder.seedsPerSecond, 0)
        XCTAssertNil(finder.timeToSeed)
        commands.waiting = false
        commands.local = false
        commands.peerEnabled = false
        cluster.refresh()
        XCTAssertEqual(finder.seedsPerSecond, 0, "disabled workers must not leave a stale rate")
        commands.peerEnabled = true
        cluster.refresh()
        XCTAssertEqual(finder.seedsPerSecond, 420.5)
        let saved = try XCTUnwrap(SearchCheckpoint.load(from: url))
        XCTAssertEqual(saved.collected.first?.selectedTrinket, "mossy_clump")
        XCTAssertNil(saved.baseRun, "an active traversal has no safe resume hint")
        XCTAssertNil(saved.pending, "a relaunch cannot silently switch to a local scan")
        cluster.disconnect()
        await finder.waitUntilSettled()
        XCTAssertEqual(finder.state, .cancelled)
        XCTAssertEqual(finder.baseRun?.resumeFrom, 10)
        let opens = await engine.opens
        XCTAssertEqual(opens, 1)
    }

    func testSameControllerCanContinueACappedRunAndStandaloneCheckpointsStillReopen() async throws {
        for distributed in [true, false] {
            let cluster = distributed ? online() : ClusterSession(deviceName: "Mac", command: commands.send)
            let engine = FinderProbe(capped: distributed)
            let url = URL.temporaryDirectory.appendingPathComponent(UUID().uuidString).appendingPathComponent("search.json")
            defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
            let finder = SearchController(engine: engine, checkpointURL: url, checkpointInterval: .zero, cluster: cluster)
            finder.start(try query().searchRequest())
            if distributed {
                try await waitUntil("finishing the first scan") { await engine.betweenSessions }
                await engine.finishClosing()
            }
            await finder.waitUntilSettled()
            let opens = await engine.opens
            XCTAssertEqual(opens, 2)
            XCTAssertEqual(finder.state, .completed)
            XCTAssertEqual(finder.baseRun?.remaining, 0)
            XCTAssertFalse(cluster.hasFinders)
            cluster.shutdown()
        }
    }

    func testCappedScanDoesNotContinueLocallyOnDisconnectOrUnpolledTakeover() async throws {
        for takeover in [false, true] {
            let cluster = online()
            let engine = FinderProbe(capped: true)
            let finder = SearchController(engine: engine, cluster: cluster)
            finder.start(try query().searchRequest())
            try await waitUntil("draining a capped traversal") { await engine.betweenSessions }
            if takeover {
                commands.state = "error"
            } else {
                cluster.disconnect()
                cluster.paste(commands.host)
                XCTAssertFalse(cluster.canConnect, "a different controller cannot inherit this operation")
            }
            await engine.finishClosing()
            await finder.waitUntilSettled()
            let opens = await engine.opens
            XCTAssertEqual(opens, 1)
            XCTAssertEqual(finder.state, .cancelled)
            XCTAssertEqual(finder.baseRun?.resumeFrom, 10)
            XCTAssertFalse(finder.hasPendingSearch)
            XCTAssertFalse(cluster.hasFinders)
        }
    }

    func testHelperAndLocalFinderSearchAreMutuallyExclusive() async throws {
        let cluster = ClusterSession(deviceName: "Mac", command: commands.send)
        let engine = FinderProbe()
        let finder = SearchController(engine: engine, cluster: cluster)
        let request = try query().searchRequest()

        // Local search blocks joining as a helper.
        cluster.select(.help)
        cluster.helper.address = commands.address
        XCTAssertTrue(cluster.helper.canJoin)
        finder.start(request)
        try await waitUntil("local search running") { finder.isRunning }
        XCTAssertFalse(cluster.helper.canJoin)
        cluster.helper.join()
        XCTAssertTrue(commands.types.isEmpty)
        finder.cancel()
        await finder.waitUntilSettled()
        XCTAssertTrue(cluster.helper.canJoin)

        // Active helper blocks starting a Finder search.
        cluster.helper.join()
        XCTAssertNotNil(cluster.helper.status)
        XCTAssertFalse(finder.canStart)
        XCTAssertEqual(finder.startBlockedMessage, "Stop helping in Environments before starting a search.")
        finder.start(request)
        XCTAssertFalse(finder.isRunning)

        cluster.helper.stop()
        XCTAssertNil(cluster.helper.status)
        XCTAssertTrue(finder.canStart)
        XCTAssertNil(finder.startBlockedMessage)
        cluster.shutdown()
    }
}
