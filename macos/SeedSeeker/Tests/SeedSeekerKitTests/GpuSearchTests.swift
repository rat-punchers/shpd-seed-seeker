import Foundation
import Observation
import XCTest
@testable import SeedSeekerKit

/// A search whose GPU status follows a script, repeating its last entry.
actor GpuScriptSession: SeedFinderSearchSession {
    private var script: [GpuStatus]
    private var stopped = false
    private let result: SeedResult?
    private let remaining: Int64
    private var delivered = false

    init(_ script: [GpuStatus], result: SeedResult? = nil, remaining: Int64 = 100) {
        self.script = script; self.result = result; self.remaining = remaining
    }
    func say(_ status: GpuStatus) { script = [status] }
    func poll(_ maximum: Int) async throws -> [SeedResult] {
        guard !delivered, let result else { return [] }
        delivered = true; return [result]
    }
    func status() async throws -> SearchStatus {
        SearchStatus(state: stopped ? .cancelled : .running, scannedSeeds: 3, totalSeeds: 103,
                     errorCode: 0, matchProbability: 0.01)
    }
    func resumeHint() async throws -> ResumeHint { ResumeHint(position: 3, remaining: remaining) }
    func gpuStatus() async -> GpuStatus { script.count > 1 ? script.removeFirst() : script[0] }
    func cancel() async { stopped = true }
    func close() async { stopped = true }
}

/// Hands out its sessions in order, for a fresh search and each reopening.
actor GpuScriptEngine: SeedFinderEngine {
    private var sessions: [GpuScriptSession]
    private(set) var opened = 0
    private let onOpen: (@Sendable () -> Void)?
    init(_ sessions: [GpuScriptSession], onOpen: (@Sendable () -> Void)? = nil) {
        self.sessions = sessions; self.onOpen = onOpen
    }
    private func next() throws -> any SeedFinderSearchSession {
        guard !sessions.isEmpty else { throw SeedFinderEngineError.internalFailure }
        opened += 1; onOpen?()
        return sessions.removeFirst()
    }
    func startSearch(_ request: SearchRequest, workers: Int) async throws -> any SeedFinderSearchSession { try next() }
    func startResumedSearch(_ request: SearchRequest, resumeFrom: Int64, scanLen: Int64,
                            workers: Int) async throws -> any SeedFinderSearchSession { try next() }
    func filterSeeds(_ request: SearchRequest, seeds: [String]) async throws -> [String] {
        try await Task.sleep(for: .milliseconds(80)); return seeds
    }
    func scoutSeed(_ seed: String, challenges: Int) async throws -> ScoutWorld { throw SeedFinderEngineError.invalidArgument }
}

/// A session from before GPU support, relying on the protocol's default.
private struct PlainSession: SeedFinderSearchSession {
    func poll(_ maximum: Int) async throws -> [SeedResult] { [] }
    func status() async throws -> SearchStatus { throw SeedFinderEngineError.internalFailure }
    func resumeHint() async throws -> ResumeHint { throw SeedFinderEngineError.internalFailure }
    func cancel() async {}
    func close() async {}
}

@MainActor
final class GpuSearchTests: XCTestCase {
    private let active = GpuStatus(state: .active)
    private let starting = GpuStatus(state: .starting)
    private let lost = GpuStatus(state: .failed, reason: .deviceLost)

    private func query() throws -> SavedQuery {
        SavedQuery(requirements: [try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand)])
    }
    private func start(_ controller: SearchController) throws { controller.start(try query().searchRequest()) }

    /// Records every status the controller shows, so a blink cannot hide
    /// between two reads.
    @MainActor private final class History {
        var states: [GpuState] = []
        var tag: [Bool] = []
        func follow(_ controller: SearchController) {
            withObservationTracking {
                states.append(controller.gpuStatus.state); tag.append(controller.showsGpuTag)
            } onChange: { [weak self, weak controller] in
                Task { @MainActor in if let self, let controller { self.follow(controller) } }
            }
        }
    }

    func testSessionsWithoutGpuSupportReadAsOff() async {
        let status = await PlainSession().gpuStatus()
        XCTAssertEqual(status, .off)
    }

    func testTagFollowsTheStatusAndOnlyWhileRunning() async throws {
        let session = GpuScriptSession([starting])
        let gpuEngine = SpyGpuEngine(info: GpuInfo(state: .ready, deviceName: "Apple M4 Pro"))
        let gpu = GpuController(engine: gpuEngine, defaults: try scratchDefaults())
        let controller = SearchController(engine: GpuScriptEngine([session]), gpu: gpu)
        XCTAssertEqual(gpuEngine.calls, [], "nothing asks for the GPU before the first search")
        try start(controller)
        XCTAssertFalse(controller.showsGpuTag, "preparing is CPU-only")
        try await waitUntil("the GPU starts") { controller.gpuStatus.state == .starting }
        XCTAssertFalse(controller.showsGpuTag)
        await session.say(active)
        try await waitUntil("the tag shows") { controller.showsGpuTag }
        try await waitUntil("the device is known") { gpu.info.deviceName == "Apple M4 Pro" }
        controller.cancel()
        await controller.waitUntilSettled()
        XCTAssertFalse(controller.showsGpuTag, "the tag leaves with the other live figures")
        XCTAssertEqual(controller.gpuStatus.state, .active, "the status line still describes the last search")
    }

    func testAGpuFailureLeavesTheSearchAlone() async throws {
        let session = GpuScriptSession([active, lost])
        let controller = SearchController(engine: GpuScriptEngine([session]))
        try start(controller)
        try await waitUntil("the GPU fails") { controller.gpuStatus.state == .failed }
        XCTAssertTrue(controller.isRunning)
        XCTAssertEqual(controller.state, .running)
        XCTAssertNil(controller.message)
        XCTAssertEqual(controller.errorCode, 0)
        controller.cancel()
        await controller.waitUntilSettled()
        XCTAssertEqual(controller.state, .cancelled)
    }

    func testNewSearchesClearsAndImportsResetTheStatus() async throws {
        let seed = SeedResult(seed: "AAA-AAA-AAA", matchedRequirements: 1)
        let sessions = (0..<4).map { _ in GpuScriptSession([active], result: seed) } + [GpuScriptSession([starting])]
        let controller = SearchController(engine: GpuScriptEngine(sessions))
        func runToActive() async throws {
            try start(controller)
            try await waitUntil("the GPU is active") { controller.gpuStatus.state == .active }
            controller.cancel()
            await controller.waitUntilSettled()
            XCTAssertEqual(controller.gpuStatus.state, .active)
        }
        try await runToActive()
        controller.clearResults()
        XCTAssertEqual(controller.gpuStatus, .off)
        try await runToActive()
        controller.clearDisplayedResults()
        XCTAssertEqual(controller.gpuStatus, .off)
        try await runToActive()
        controller.loadImported(seeds: [seed.seed], query: try query())
        XCTAssertEqual(controller.gpuStatus, .off)
        try await runToActive()
        // The pool is not empty now, so this search first re-checks it.
        try start(controller)
        XCTAssertEqual(controller.gpuStatus, .off)
        try await waitUntil("saved seeds are checked") { controller.refineProgress != nil }
        XCTAssertFalse(controller.showsGpuTag)
        controller.cancel()
        await controller.waitUntilSettled()
    }

    func testReopenedSessionsDoNotBlink() async throws {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString).appendingPathComponent("search.json")
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let last = GpuScriptSession([starting, starting, active], remaining: 100)
        let engine = GpuScriptEngine([GpuScriptSession([active]), GpuScriptSession([starting, active]), last])
        let controller = SearchController(engine: engine, checkpointURL: url, checkpointInterval: .milliseconds(400))
        let history = History()
        history.follow(controller)
        try start(controller)
        try await waitUntil("two checkpoints passed") { await engine.opened == 3 }
        try await Task.sleep(for: .milliseconds(200))
        XCTAssertTrue(controller.showsGpuTag)
        XCTAssertEqual(history.states.filter { $0 == .starting }, [])
        let shown = try XCTUnwrap(history.tag.firstIndex(of: true))
        XCTAssertFalse(history.tag[shown...].contains(false), "the tag blinked: \(history.tag)")
        // Only `starting` is skipped: anything else a reopened session says counts.
        await last.say(.off)
        try await waitUntil("switching off is shown") { controller.gpuStatus == .off }
        controller.cancel()
        await controller.waitUntilSettled()
    }

    func testTryAgainDropsTheFailureUntilTheEngineSaysSomethingNew() async throws {
        let session = GpuScriptSession([lost])
        let gpuEngine = SpyGpuEngine(info: GpuInfo(state: .failed, reason: .deviceLost))
        let gpu = GpuController(engine: gpuEngine, defaults: try scratchDefaults())
        let controller = SearchController(engine: GpuScriptEngine([session]), gpu: gpu)
        try start(controller)
        try await waitUntil("the failure shows") { controller.gpuStatus.state == .failed && gpu.info.state == .failed }
        gpuEngine.answer(with: GpuInfo(state: .ready, deviceName: "Apple M4 Pro"))
        controller.retryGpu()
        try await waitUntil("the probe succeeds") { gpu.info.state == .ready }
        XCTAssertTrue(gpuEngine.calls.contains(.retry))
        // The running session repeats its failure until it closes.
        try await Task.sleep(for: .milliseconds(350))
        let row = GpuSetting(info: gpu.info, status: controller.gpuStatus, enabled: true, isSearching: true)
        XCTAssertEqual(row.statusLine, "Apple M4 Pro")
        await session.say(active)
        try await waitUntil("news counts again") { controller.gpuStatus.state == .active }
        controller.cancel()
        await controller.waitUntilSettled()
    }

    // MARK: First-use note

    private func activeController(_ gpu: GpuController? = nil) async throws -> SearchController {
        let controller = SearchController(engine: GpuScriptEngine([GpuScriptSession([active]), GpuScriptSession([active])]), gpu: gpu)
        try start(controller)
        try await waitUntil("the GPU is active") { controller.gpuStatus.state == .active }
        return controller
    }

    func testNoteWaitsTwoSecondsThenShowsOnceAndOutlivesTheSearch() async throws {
        XCTAssertEqual(SearchController.gpuIntroDelay, .seconds(2))
        let defaults = try scratchDefaults()
        let controller = try await activeController()
        let waiting = Task { await controller.introduceGpu(after: .milliseconds(200), defaults: defaults) }
        try await Task.sleep(for: .milliseconds(50))
        XCTAssertFalse(controller.showsGpuIntro)
        XCTAssertFalse(GpuPersistence.isIntroSeen(defaults))
        await waiting.value
        XCTAssertTrue(controller.showsGpuIntro)
        XCTAssertTrue(GpuPersistence.isIntroSeen(defaults), "seen is stored while the note is still up")
        controller.cancel()
        await controller.waitUntilSettled()
        XCTAssertTrue(controller.showsGpuIntro, "the end of the search leaves it readable")
        controller.dismissGpuIntro()
        XCTAssertFalse(controller.showsGpuIntro)
        await controller.introduceGpu(after: .zero, defaults: defaults)
        XCTAssertFalse(controller.showsGpuIntro, "it never comes back")
    }

    func testInterruptedWaitStartsOver() async throws {
        let defaults = try scratchDefaults()
        let controller = try await activeController()
        // What the views do when the results or the app leave the screen.
        let waiting = Task { await controller.introduceGpu(after: .seconds(5), defaults: defaults) }
        try await Task.sleep(for: .milliseconds(30))
        waiting.cancel()
        await waiting.value
        XCTAssertFalse(controller.showsGpuIntro)
        XCTAssertFalse(GpuPersistence.isIntroSeen(defaults))
        await controller.introduceGpu(after: .milliseconds(10), defaults: defaults)
        XCTAssertTrue(controller.showsGpuIntro)
        controller.cancel()
        await controller.waitUntilSettled()
    }

    func testNoteNeedsAnActiveGpuThroughout() async throws {
        var checks: [(status: GpuStatus, controller: SearchController, defaults: UserDefaults, waiting: Task<Void, Never>)] = []
        for status in [GpuStatus.off, starting, .init(state: .idle, reason: .lowGain), lost,
                       .init(state: .unavailable, reason: .noAdapter)] {
            let defaults = try scratchDefaults()
            let session = GpuScriptSession([active])
            let controller = SearchController(engine: GpuScriptEngine([session]))
            try start(controller)
            try await waitUntil("the GPU is active") { controller.gpuStatus.state == .active }
            let waiting = Task { await controller.introduceGpu(after: .milliseconds(600), defaults: defaults) }
            await session.say(status)
            checks.append((status, controller, defaults, waiting))
        }
        for check in checks {
            await check.waiting.value
            XCTAssertEqual(check.controller.gpuStatus, check.status)
            XCTAssertFalse(check.controller.showsGpuIntro, "\(check.status)")
            XCTAssertFalse(GpuPersistence.isIntroSeen(check.defaults), "\(check.status)")
            check.controller.cancel()
            await check.controller.waitUntilSettled()
        }
    }

    func testNoteLeavesWithItsSearchOrTheSwitch() async throws {
        func shown(_ gpu: GpuController? = nil) async throws -> SearchController {
            let controller = try await activeController(gpu)
            await controller.introduceGpu(after: .zero, defaults: try scratchDefaults())
            controller.cancel()
            await controller.waitUntilSettled()
            XCTAssertTrue(controller.showsGpuIntro)
            return controller
        }
        let cleared = try await shown()
        cleared.clearResults()
        XCTAssertFalse(cleared.showsGpuIntro)
        let restarted = try await shown()
        try start(restarted)
        XCTAssertFalse(restarted.showsGpuIntro)
        restarted.cancel()
        await restarted.waitUntilSettled()
        let defaults = try scratchDefaults()
        let switched = try await shown(GpuController(engine: SpyGpuEngine(), defaults: defaults))
        switched.setGpuEnabled(false)
        XCTAssertFalse(switched.showsGpuIntro)
        XCTAssertFalse(GpuPersistence.isEnabled(defaults))
    }

    // MARK: Rate

    func testRateIsMeasuredBetweenChangesOfTheCount() {
        let start = ContinuousClock.now
        var meter = SeedRateMeter(startedAt: start)
        meter.observe(0, at: start + .milliseconds(150))
        XCTAssertEqual(meter.seedsPerSecond, 0)
        meter.observe(1_000_000, at: start + .milliseconds(500))
        XCTAssertEqual(meter.seedsPerSecond, 2_000_000, accuracy: 1)
        // Polls without news keep the rate instead of dragging it to zero.
        for poll in 1...5 { meter.observe(1_000_000, at: start + .milliseconds(500 + poll * 150)) }
        XCTAssertEqual(meter.seedsPerSecond, 2_000_000, accuracy: 1)
        // The next step spans the whole second since the last one.
        meter.observe(5_000_000, at: start + .milliseconds(1_500))
        XCTAssertEqual(meter.seedsPerSecond, 2_000_000 * 0.7 + 4_000_000 * 0.3, accuracy: 1)
        // A reopened session counts from zero and keeps the rate.
        meter.restart(at: start + .milliseconds(1_600))
        meter.observe(0, at: start + .milliseconds(1_700))
        XCTAssertEqual(meter.seedsPerSecond, 2_600_000, accuracy: 1)
        meter.observe(260_000, at: start + .milliseconds(1_700))
        XCTAssertEqual(meter.seedsPerSecond, 2_600_000, accuracy: 1)
    }

    func testRatesFormatUpToBillions() {
        XCTAssertEqual(NumberFormat.seedRate(0), "—")
        XCTAssertEqual(NumberFormat.seedRate(950), "950")
        XCTAssertEqual(NumberFormat.seedRate(4_600), "4.6k")
        XCTAssertEqual(NumberFormat.seedRate(291_000_000), "291.0M")
        XCTAssertEqual(NumberFormat.seedRate(1_200_000_000), "1.2B")
    }
}
