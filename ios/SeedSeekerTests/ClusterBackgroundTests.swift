// SPDX-License-Identifier: GPL-3.0-or-later
import UIKit
import XCTest
@testable import SeedSeeker
@testable import SeedSeekerKit

@MainActor
final class ClusterBackgroundTests: XCTestCase {
    func testOnlyRealBackgroundCancelsDistributedSearchAndLeavesNoAutomaticRestart() async throws {
        let commands = ClusterCommands()
        let cluster = ClusterSession(deviceName: "iPhone", command: commands.send)
        commands.state = "online"
        commands.searching = true
        cluster.openPanel()
        cluster.closePanel()
        let notifications = NotificationCenter()
        let engine = GpuScriptEngine([GpuScriptSession([.off])])
        let controller = SearchController(engine: engine, cluster: cluster)
        let gpu = GpuController(engine: SpyGpuEngine(), defaults: try scratchDefaults())
        let background = BackgroundSearch(controller: controller, gpu: gpu, cluster: cluster,
                                          notifications: notifications, isInBackground: { false })
        controller.start(try SavedQuery(requirements: [
            try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand)
        ]).searchRequest())
        try await waitUntil("the search starts") { controller.scannedSeeds > 0 }
        notifications.post(name: UIApplication.willResignActiveNotification, object: nil)
        XCTAssertTrue(cluster.online)
        XCTAssertTrue(controller.isRunning)
        notifications.post(name: UIApplication.didEnterBackgroundNotification, object: nil)
        XCTAssertEqual(commands.types.last, "disconnect")
        XCTAssertNil(cluster.status)
        background.didEnterBackground()
        await controller.waitUntilSettled()
        XCTAssertEqual(controller.state, .cancelled)
        XCTAssertFalse(controller.hasPendingSearch)
        background.didBecomeActive()
        XCTAssertFalse(controller.isRunning)
        XCTAssertEqual(commands.types.filter { $0 == "disconnect" }.count, 1)
    }

    func testBackgroundDuringPreparationCannotResumeLocally() async throws {
        let commands = ClusterCommands()
        let cluster = ClusterSession(deviceName: "iPhone", command: commands.send)
        commands.state = "online"
        cluster.openPanel()
        let notifications = NotificationCenter()
        let engine = GpuScriptEngine([])
        let controller = SearchController(engine: engine, cluster: cluster)
        let gpu = GpuController(engine: SpyGpuEngine(), defaults: try scratchDefaults())
        let background = BackgroundSearch(controller: controller, gpu: gpu, cluster: cluster,
                                          notifications: notifications, isInBackground: { false })
        controller.start(try SavedQuery(requirements: [
            try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand)
        ]).searchRequest())
        XCTAssertTrue(controller.isPreparing)
        XCTAssertEqual(cluster.status?.searching, false)
        notifications.post(name: UIApplication.didEnterBackgroundNotification, object: nil)
        XCTAssertFalse(controller.hasPendingSearch)
        background.didEnterBackground()
        background.didBecomeActive()
        await controller.waitUntilSettled()
        XCTAssertEqual(controller.state, .cancelled)
        XCTAssertFalse(controller.hasPendingSearch)
        let opened = await engine.opened
        XCTAssertEqual(opened, 0)
        XCTAssertEqual(commands.types, ["controller", "disconnect"])
    }

    func testBackgroundStopsAnOpenHelper() async throws {
        let commands = ClusterCommands()
        let cluster = ClusterSession(deviceName: "iPad", command: commands.send)
        cluster.select(.help)
        cluster.helper.address = commands.address
        cluster.helper.join()
        let gpu = GpuController(engine: SpyGpuEngine(), defaults: try scratchDefaults())
        let background = BackgroundSearch(controller: SearchController(engine: GpuScriptEngine([])),
                                          gpu: gpu, cluster: cluster, notifications: NotificationCenter())
        background.didEnterBackground()
        XCTAssertEqual(commands.types, ["join", "leave"])
        XCTAssertNil(cluster.helper.status)
        XCTAssertNil(cluster.helper.host)
    }

    func testDistributedSearchSkipsContinuedProcessingSubmission() async throws {
        let commands = ClusterCommands()
        let cluster = ClusterSession(deviceName: "iPhone", command: commands.send)
        commands.state = "online"
        commands.searching = true
        cluster.openPanel()
        cluster.closePanel()
        let submitted = SubmissionCounter()
        var finished: [Bool] = []
        let engine = GpuScriptEngine([GpuScriptSession([.off])])
        let controller = SearchController(engine: engine, cluster: cluster)
        let gpu = GpuController(engine: SpyGpuEngine(), defaults: try scratchDefaults())
        let background = BackgroundSearch(
            controller: controller, gpu: gpu, cluster: cluster,
            notifications: NotificationCenter(), isInBackground: { false },
            submitContinuedTask: { _, _, _ in await submitted.increment(); return true },
            pollInterval: .milliseconds(20),
            onFinish: { finished.append($0) }
        )
        controller.start(try SavedQuery(requirements: [
            try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand)
        ]).searchRequest())
        background.start()
        try await waitUntil("the distributed search starts") { controller.scannedSeeds > 0 }
        let count = await submitted.value
        XCTAssertEqual(count, 0, "distributed searches must not submit BGContinuedProcessingTask")
        XCTAssertTrue(finished.isEmpty)
        background.didEnterBackground()
        await controller.waitUntilSettled()
        XCTAssertEqual(controller.state, .cancelled)
        XCTAssertFalse(controller.hasPendingSearch)
    }

    func testCancelledLocalSearchNeverReportsContinuedProcessingSuccess() async throws {
        let submitted = SubmissionCounter()
        var finished: [Bool] = []
        let engine = GpuScriptEngine([GpuScriptSession([.off])])
        let controller = SearchController(engine: engine)
        let gpu = GpuController(engine: SpyGpuEngine(), defaults: try scratchDefaults())
        let background = BackgroundSearch(
            controller: controller, gpu: gpu,
            notifications: NotificationCenter(), isInBackground: { false },
            submitContinuedTask: { _, _, _ in await submitted.increment(); return true },
            pollInterval: .milliseconds(20),
            onFinish: { finished.append($0) }
        )
        controller.start(try SavedQuery(requirements: [
            try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand)
        ]).searchRequest())
        background.start()
        try await waitUntil("submission recorded") { await submitted.value == 1 }
        try await waitUntil("local search running") { controller.scannedSeeds > 0 }
        background.stop()
        await controller.waitUntilSettled()
        try await waitUntil("observer finishes") { !finished.isEmpty }
        XCTAssertEqual(controller.state, .cancelled)
        XCTAssertEqual(finished, [false])
    }

    func testCompletedLocalSearchReportsContinuedProcessingSuccess() async throws {
        let submitted = SubmissionCounter()
        var finished: [Bool] = []
        let controller = SearchController(engine: ImmediateCompleteEngine())
        let gpu = GpuController(engine: SpyGpuEngine(), defaults: try scratchDefaults())
        let background = BackgroundSearch(
            controller: controller, gpu: gpu,
            notifications: NotificationCenter(), isInBackground: { false },
            submitContinuedTask: { _, _, _ in await submitted.increment(); return true },
            pollInterval: .milliseconds(20),
            onFinish: { finished.append($0) }
        )
        controller.start(try SavedQuery(requirements: [
            try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand)
        ]).searchRequest())
        background.start()
        await controller.waitUntilSettled()
        try await waitUntil("observer finishes") { !finished.isEmpty }
        let count = await submitted.value
        XCTAssertEqual(count, 1)
        XCTAssertEqual(controller.state, .completed)
        XCTAssertEqual(finished, [true])
    }
}

private actor SubmissionCounter {
    private(set) var value = 0
    func increment() { value += 1 }
}

private actor ImmediateCompleteEngine: SeedFinderEngine, SeedFinderSearchSession {
    func startSearch(_ request: SearchRequest, workers: Int) async throws -> any SeedFinderSearchSession { self }
    func startResumedSearch(_ request: SearchRequest, resumeFrom: Int64, scanLen: Int64,
                            workers: Int) async throws -> any SeedFinderSearchSession { self }
    func filterSeeds(_ request: SearchRequest, seeds: [String]) async throws -> [String] { seeds }
    func scoutSeed(_ seed: String, challenges: Int) async throws -> ScoutWorld { throw SeedFinderEngineError.invalidArgument }
    func poll(_ maximum: Int) async throws -> [SeedResult] { [] }
    func status() async throws -> SearchStatus {
        SearchStatus(state: .completed, scannedSeeds: 100, totalSeeds: 100, errorCode: 0, matchProbability: 0.01)
    }
    func resumeHint() async throws -> ResumeHint { ResumeHint(position: 100, remaining: 0) }
    func gpuStatus() async -> GpuStatus { .off }
    func cancel() async {}
    func close() async {}
}
