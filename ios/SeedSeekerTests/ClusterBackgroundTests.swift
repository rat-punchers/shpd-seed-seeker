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
        cluster.helper.paste(commands.link)
        cluster.helper.join()
        let gpu = GpuController(engine: SpyGpuEngine(), defaults: try scratchDefaults())
        let background = BackgroundSearch(controller: SearchController(engine: GpuScriptEngine([])),
                                          gpu: gpu, cluster: cluster, notifications: NotificationCenter())
        background.didEnterBackground()
        XCTAssertEqual(commands.types, ["join", "leave"])
        XCTAssertNil(cluster.helper.status)
        XCTAssertFalse(cluster.helper.canJoin)
    }
}
