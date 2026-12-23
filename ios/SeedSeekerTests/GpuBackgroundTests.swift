// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import UIKit
import XCTest
@testable import SeedSeeker
@testable import SeedSeekerKit

/// iOS forbids GPU work in the background, so it has to stop on the way out,
/// before anything else happens, and come back before the search does.
@MainActor final class GpuBackgroundTests: XCTestCase {
    private let ready = GpuInfo(state: .ready, deviceName: "Apple A20 GPU", backend: "metal")
    private let notifications = NotificationCenter()

    private func request() throws -> SearchRequest {
        try SavedQuery(requirements: [try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand)]).searchRequest()
    }

    private func checkpointURL() -> URL {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        addTeardownBlock { try? FileManager.default.removeItem(at: folder) }
        return folder.appendingPathComponent("search.json")
    }

    func testLeavingStopsTheGpuFirstEvenWithoutASearch() throws {
        let engine = SpyGpuEngine(info: ready)
        let background = BackgroundSearch(controller: SearchController(engine: GpuScriptEngine([])),
                                          gpu: GpuController(engine: engine, defaults: try scratchDefaults()),
                                          notifications: notifications, isInBackground: { false })
        // No search is running, which is the early return.
        background.didEnterBackground()
        XCTAssertEqual(engine.calls, [.setMode(false)])
        XCTAssertEqual(engine.callsOnMain, [.setMode(false)], "the stop is over before the call returns")
        background.didBecomeActive()
        XCTAssertEqual(engine.calls, [.setMode(false), .setMode(true)])
    }

    func testTheSystemNotificationStopsTheGpuBeforeSwiftUIHearsOfIt() throws {
        let engine = SpyGpuEngine(info: ready)
        var background: BackgroundSearch? = BackgroundSearch(
            controller: SearchController(engine: GpuScriptEngine([])),
            gpu: GpuController(engine: engine, defaults: try scratchDefaults()),
            notifications: notifications, isInBackground: { false })
        notifications.post(name: UIApplication.didEnterBackgroundNotification, object: nil)
        XCTAssertEqual(engine.callsOnMain, [.setMode(false)])
        // The scene phase follows; stopping twice changes nothing.
        background?.didEnterBackground()
        background?.didBecomeActive()
        XCTAssertEqual(engine.calls, [.setMode(false), .setMode(false), .setMode(true)])
        background = nil
        notifications.post(name: UIApplication.didEnterBackgroundNotification, object: nil)
        XCTAssertEqual(engine.calls.count, 3, "the observer leaves with its owner")
    }

    func testReturningRestoresTheGpuBeforeTheSearchResumes() async throws {
        let spy = SpyGpuEngine(info: ready)
        let modes = ModesAtOpen()
        let engine = GpuScriptEngine([GpuScriptSession([.init(state: .active)]), GpuScriptSession([.init(state: .active)])]) {
            modes.append(spy.calls.last { $0 == .setMode(true) || $0 == .setMode(false) })
        }
        let gpu = GpuController(engine: spy, defaults: try scratchDefaults())
        let controller = SearchController(engine: engine, checkpointURL: checkpointURL(), gpu: gpu)
        let background = BackgroundSearch(controller: controller, gpu: gpu,
                                          notifications: notifications, isInBackground: { false })
        controller.start(try request())
        try await waitUntil("the GPU is active") { controller.showsGpuTag }
        background.didEnterBackground()
        XCTAssertEqual(spy.callsOnMain.last, .setMode(false))
        await controller.waitUntilSettled()
        XCTAssertTrue(controller.hasPendingSearch)
        background.didBecomeActive()
        try await waitUntil("the search is back") { controller.showsGpuTag }
        XCTAssertEqual(modes.values, [nil, .setMode(true)], "the GPU was on before the search reopened")
        controller.cancel()
        await controller.waitUntilSettled()
    }

    func testABackgroundLaunchLeavesTheGpuOffUntilTheAppIsInFront() throws {
        let engine = SpyGpuEngine(info: ready)
        var inBackground = true
        let background = BackgroundSearch(controller: SearchController(engine: GpuScriptEngine([])),
                                          gpu: GpuController(engine: engine, defaults: try scratchDefaults()),
                                          notifications: notifications, isInBackground: { inBackground })
        background.didBecomeActive()
        XCTAssertEqual(engine.calls, [.setMode(false)])
        inBackground = false
        background.didBecomeActive()
        XCTAssertEqual(engine.calls, [.setMode(false), .setMode(true)])
    }

    func testASwitchTurnedOffStaysOffOnReturn() throws {
        let defaults = try scratchDefaults()
        defaults.set(false, forKey: GpuPersistence.defaultsKey)
        let engine = SpyGpuEngine(info: ready)
        let background = BackgroundSearch(controller: SearchController(engine: GpuScriptEngine([])),
                                          gpu: GpuController(engine: engine, defaults: defaults),
                                          notifications: notifications, isInBackground: { false })
        background.didEnterBackground()
        background.didBecomeActive()
        XCTAssertEqual(engine.calls, [.setMode(false)])
    }

    #if targetEnvironment(simulator)
    /// The Simulator's Metal aborts the process when the engine opens a device,
    /// so reaching the end of this search is the test.
    func testTheSimulatorNeverTouchesTheGpu() async throws {
        let engine = ProductionSeedFinderEngine()
        let gpu = GpuController(engine: engine, defaults: try scratchDefaults())
        gpu.configure(stateDirectory: checkpointURL().deletingLastPathComponent())
        gpu.setEnabled(true)
        try await waitUntil("the answer is in") { gpu.info.state != .unknown }
        XCTAssertEqual(gpu.info, GpuInfo(state: .unavailable, reason: .noAdapter))
        let trinkets = try ["eye_of_newt", "dimensional_sundial"].enumerated().map {
            try ItemRequirement(key: Int64($0.offset + 1), item: ItemCatalog.findById($0.element), upgrade: 0,
                                kind: .trinket, upgradeMatch: .any)
        }
        let session = try await engine.startResumedSearch(
            SavedQuery(requirements: trinkets, maximumDepth: 4).searchRequest(), resumeFrom: 0, scanLen: 1_024, workers: 1)
        try await waitUntil("the search ends") {
            _ = try? await session.poll(1_024)
            return (try? await session.status().state) != .running
        }
        let status = await session.gpuStatus()
        XCTAssertEqual(status, .off)
        await session.close()
    }
    #endif

    // MARK: Views

    /// Draws a view in a phone-sized window of the test host. The runner's
    /// `SEEDSEEKER_RENDER_DIR` keeps the picture, for looking at it.
    private func show(_ view: some View, width: CGFloat, name: String, for time: Duration = .milliseconds(500),
                      scenePhase: ScenePhase = .active) async throws {
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: width, height: 667)
        window.overrideUserInterfaceStyle = .dark
        window.rootViewController = UIHostingController(rootView: view.environment(\.scenePhase, scenePhase))
        window.isHidden = false
        defer { window.isHidden = true }
        try await Task.sleep(for: time)
        let picture = UIGraphicsImageRenderer(bounds: window.bounds).image { _ in
            window.drawHierarchy(in: window.bounds, afterScreenUpdates: true)
        }
        XCTAssertEqual(picture.size.width, width)
        if let folder = ProcessInfo.processInfo.environment["SEEDSEEKER_RENDER_DIR"] {
            try XCTUnwrap(picture.pngData()).write(to: URL(fileURLWithPath: folder).appendingPathComponent("\(name).png"))
        }
    }

    /// The real Finder page with the GPU on its search: the tag in the lens,
    /// then the note after the page has been in front for two seconds.
    func testTheFinderShowsTheTagThenTheNoteOnce() async throws {
        let defaults = try scratchDefaults()
        let gpu = GpuController(engine: SpyGpuEngine(info: ready), defaults: defaults)
        let session = GpuScriptSession([.init(state: .active)], result: SeedResult(seed: "AAA-AAA-AAA", matchedRequirements: 1))
        let model = AppModel(defaults: defaults, checkpointURL: checkpointURL(), gpu: gpu,
                             engine: GpuScriptEngine([session]))
        model.search()
        XCTAssertTrue(model.showResults)
        try await waitUntil("the tag shows") { model.controller.showsGpuTag && gpu.info == self.ready }
        try await show(NavigationStack { FinderHost(model: model) }, width: 375, name: "finder-tag")
        XCTAssertFalse(model.controller.showsGpuIntro, "half a second in front is not enough")
        try await show(NavigationStack { FinderHost(model: model) }.dynamicTypeSize(.accessibility2), width: 375,
                       name: "finder-tag-accessibility")
        try await show(NavigationStack { FinderHost(model: model) }, width: 375, name: "finder-inactive",
                       for: .milliseconds(2_400), scenePhase: .inactive)
        XCTAssertFalse(model.controller.showsGpuIntro, "the app is not in front")
        XCTAssertFalse(GpuPersistence.isIntroSeen(defaults))
        try await show(NavigationStack { FinderHost(model: model) }, width: 375, name: "finder-note",
                       for: .milliseconds(3_000))
        XCTAssertTrue(model.controller.showsGpuIntro)
        XCTAssertTrue(GpuPersistence.isIntroSeen(defaults))
        model.showResults = false
        model.tab = .scout
        model.showResults = true
        model.tab = .finder
        XCTAssertTrue(model.controller.showsGpuIntro, "it survives leaving the results page")
        try await show(SearchSettingsView(query: .constant(model.query), controller: model.controller, gpu: gpu, enabled: false),
                       width: 375, name: "settings")
        model.controller.cancel()
        await model.controller.waitUntilSettled()
    }

    /// Width of the lens's text column on a 375-point phone: the bar's
    /// margins, the stop button, the found count and the lens's own insets.
    private let narrowLens: CGFloat = 375 - 32 - 64 - 25 - 48

    private func size(_ view: some View, width: CGFloat, type: DynamicTypeSize = .large) -> CGSize {
        UIHostingController(rootView: view.dynamicTypeSize(type))
            .sizeThatFits(in: CGSize(width: width, height: .greatestFiniteMagnitude))
    }

    func testTheTagSharesTheEstimateLineAndGetsItsOwnAtAccessibilitySizes() {
        let long = "p 1.2x10^-4% · est 12.3 minutes", short = "est 12.3 minutes"
        func line(_ gpu: GpuInfo?) -> EstimateLine { EstimateLine(text: long, shortText: short, gpu: gpu) }
        for width in [narrowLens, 420] {
            XCTAssertLessThanOrEqual(size(line(ready), width: width).width, width, "nothing overflows the lens")
            XCTAssertEqual(size(line(ready), width: width).height, size(line(nil), width: 420).height, accuracy: 4)
        }
        let wide: CGFloat = 1_000
        XCTAssertGreaterThan(size(line(ready), width: wide, type: .accessibility2).height,
                             size(line(nil), width: wide, type: .accessibility2).height * 1.5)
    }
}

private struct FinderHost: View {
    let model: AppModel
    @Namespace private var zoom
    var body: some View { FinderView(model: model, sheetZoom: zoom).tint(AppTheme.accent) }
}

/// The GPU mode in force each time the search engine opened a session.
private final class ModesAtOpen: @unchecked Sendable {
    private let lock = NSLock()
    private var recorded: [SpyGpuEngine.Call?] = []
    var values: [SpyGpuEngine.Call?] { lock.withLock { recorded } }
    func append(_ mode: SpyGpuEngine.Call?) { lock.withLock { recorded.append(mode) } }
}
