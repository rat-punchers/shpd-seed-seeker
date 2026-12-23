import Foundation
import XCTest
@testable import SeedSeekerKit

/// When each engine call happens, on which thread and in which order.
@MainActor
final class GpuControllerTests: XCTestCase {
    private let ready = GpuInfo(state: .ready, deviceName: "Apple M4 Pro", backend: "metal")

    func testLaunchConfiguresTheSavedModeInANewFolderWithoutProbing() async throws {
        let defaults = try scratchDefaults()
        let folder = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString).appendingPathComponent("SeedSeeker", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: folder.deletingLastPathComponent()) }
        let engine = SpyGpuEngine(info: ready)
        let gpu = GpuController(engine: engine, defaults: defaults)
        gpu.configure(stateDirectory: folder)
        var isDirectory: ObjCBool = false
        XCTAssertTrue(FileManager.default.fileExists(atPath: folder.path, isDirectory: &isDirectory) && isDirectory.boolValue)
        defaults.set(false, forKey: GpuPersistence.defaultsKey)
        gpu.configure(stateDirectory: folder)
        try await Task.sleep(for: .milliseconds(50))
        XCTAssertEqual(engine.calls, [.configure(folder, enabled: true), .configure(folder, enabled: false)])
        XCTAssertEqual(gpu.info, .unknown)
        XCTAssertEqual(GpuController.stateDirectory.lastPathComponent, "SeedSeeker")
    }

    func testAFolderThatCannotExistDisablesTheMarker() throws {
        let blocker = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try Data().write(to: blocker)
        defer { try? FileManager.default.removeItem(at: blocker) }
        let engine = SpyGpuEngine()
        GpuController(engine: engine, defaults: try scratchDefaults())
            .configure(stateDirectory: blocker.appendingPathComponent("SeedSeeker"))
        XCTAssertEqual(engine.calls, [.configure(nil, enabled: true)])
    }

    func testSwitchSavesThenSetsTheModeThenAsksOffTheMainThread() async throws {
        let defaults = try scratchDefaults()
        let engine = SpyGpuEngine(info: ready)
        let gpu = GpuController(engine: engine, defaults: defaults)
        gpu.setEnabled(false)
        XCTAssertFalse(GpuPersistence.isEnabled(defaults))
        XCTAssertTrue(GpuPersistence.isIntroSeen(defaults), "touching the switch also marks the note as seen")
        gpu.setEnabled(true)
        XCTAssertTrue(GpuPersistence.isEnabled(defaults))
        try await waitUntil("both answers are in") { engine.calls.count == 4 && gpu.info == self.ready }
        XCTAssertEqual(engine.calls.filter { $0 != .info }, [.setMode(false), .setMode(true)])
        XCTAssertEqual(engine.calls.last, .info)
        XCTAssertEqual(engine.callsOnMain, [])
    }

    func testTurningOffDoesNotWaitForASlowProbe() async throws {
        let release = DispatchSemaphore(value: 0)
        let engine = SpyGpuEngine(info: ready) { release.wait() }
        let gpu = GpuController(engine: engine, defaults: try scratchDefaults())
        gpu.loadInfo()
        try await waitUntil("the probe runs") { engine.calls == [.info] }
        gpu.setEnabled(false)
        try await waitUntil("the mode is off during the probe") { engine.calls == [.info, .setMode(false)] }
        release.signal(); release.signal()
        try await waitUntil("the info is in") { gpu.info == self.ready }
    }

    func testRetryForgetsTheFailureThenProbes() async throws {
        let engine = SpyGpuEngine(info: GpuInfo(state: .failed, reason: .deviceLost))
        let gpu = GpuController(engine: engine, defaults: try scratchDefaults())
        gpu.loadInfo()
        try await waitUntil("the failure is known") { gpu.info.state == .failed }
        engine.answer(with: ready)
        gpu.retry()
        XCTAssertEqual(gpu.info, .unknown, "the failure line leaves while the probe runs")
        try await waitUntil("the GPU is back") { gpu.info == self.ready }
        XCTAssertEqual(engine.calls, [.info, .retry, .info])
        XCTAssertEqual(engine.callsOnMain, [])
    }

    func testBackgroundStopIsSynchronousAndOutlastsAQueuedSwitch() async throws {
        let engine = SpyGpuEngine(info: ready)
        let gpu = GpuController(engine: engine, defaults: try scratchDefaults())
        for _ in 0..<50 {
            // The switch's own call is still queued when the app leaves.
            gpu.setEnabled(true)
            gpu.suspendForBackground()
            XCTAssertEqual(engine.callsOnMain.last, .setMode(false))
        }
        try await waitUntil("the queue is empty") { engine.calls.filter { $0 == .info }.count == 50 }
        XCTAssertEqual(engine.calls.last { $0 == .setMode(true) || $0 == .setMode(false) }, .setMode(false))
        gpu.resumeFromBackground()
        XCTAssertEqual(engine.callsOnMain.last, .setMode(true))
    }

    func testReturnRestoresOnlyASuspendedAndSavedMode() async throws {
        let defaults = try scratchDefaults()
        let engine = SpyGpuEngine(info: ready)
        let gpu = GpuController(engine: engine, defaults: defaults)
        gpu.resumeFromBackground()
        XCTAssertEqual(engine.calls, [], "nothing was suspended")
        gpu.suspendForBackground()
        gpu.resumeFromBackground()
        XCTAssertEqual(engine.calls, [.setMode(false), .setMode(true)])
        defaults.set(false, forKey: GpuPersistence.defaultsKey)
        gpu.suspendForBackground()
        gpu.resumeFromBackground()
        XCTAssertEqual(engine.calls, [.setMode(false), .setMode(true), .setMode(false)])
    }

    func testAProbeTheBackgroundInterruptedRunsAgain() async throws {
        let engine = SpyGpuEngine()
        let gpu = GpuController(engine: engine, defaults: try scratchDefaults())
        gpu.loadInfo()
        try await waitUntil("the probe came back empty") { engine.calls == [.info] }
        gpu.suspendForBackground()
        engine.answer(with: ready)
        gpu.resumeFromBackground()
        try await waitUntil("the GPU is known") { gpu.info == self.ready }
        XCTAssertEqual(engine.calls, [.info, .setMode(false), .setMode(true), .info])
    }
}
