import AppKit
import SwiftUI
import XCTest
@testable import SeedSeeker
@testable import SeedSeekerKit

/// A search the GPU is on from the start, until it is cancelled.
private actor ActiveGpuSession: SeedFinderSearchSession {
    private var stopped = false
    func poll(_ maximum: Int) async throws -> [SeedResult] { [] }
    func status() async throws -> SearchStatus {
        SearchStatus(state: stopped ? .cancelled : .running, scannedSeeds: 1_200_000_000, totalSeeds: 5_429_503_678_976,
                     errorCode: 0, matchProbability: 0.000_001)
    }
    func resumeHint() async throws -> ResumeHint { ResumeHint(position: 3, remaining: 100) }
    func gpuStatus() async -> GpuStatus { GpuStatus(state: .active) }
    func cancel() async { stopped = true }
    func close() async { stopped = true }
}

private struct ActiveGpuEngine: SeedFinderEngine {
    func startSearch(_ request: SearchRequest, workers: Int) async throws -> any SeedFinderSearchSession { ActiveGpuSession() }
    func startResumedSearch(_ request: SearchRequest, resumeFrom: Int64, scanLen: Int64,
                            workers: Int) async throws -> any SeedFinderSearchSession { ActiveGpuSession() }
    func filterSeeds(_ request: SearchRequest, seeds: [String]) async throws -> [String] { seeds }
    func scoutSeed(_ seed: String, challenges: Int) async throws -> ScoutWorld { throw SeedFinderEngineError.invalidArgument }
}

private struct NamedGpuEngine: GpuEngine {
    let info: GpuInfo
    func gpuConfigure(stateDirectory: URL?, enabled: Bool) {}
    func gpuSetMode(enabled: Bool) -> Bool { true }
    func gpuInfo() throws -> GpuInfo { info }
    func gpuRetry() {}
}

/// The views around the GPU, drawn in a real window in light and dark. The
/// words themselves are pinned in GpuPresentationTests.
@MainActor
final class GpuViewTests: XCTestCase {
    private let ready = GpuInfo(state: .ready, deviceName: "Apple M4 Pro", backend: "metal")

    /// Lays a view out at `width` and draws it. `SEEDSEEKER_RENDER_DIR` also
    /// keeps the picture, for looking at it.
    private func draw(_ view: some View, width: CGFloat, name: String,
                      _ appearance: NSAppearance.Name) throws -> (size: CGSize, pixels: Data) {
        let host = NSHostingView(rootView: view.frame(width: width).padding(10)
            .background(Color(nsColor: .windowBackgroundColor)))
        let window = NSWindow(contentRect: NSRect(origin: .zero, size: host.fittingSize),
                              styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance(named: appearance)
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        let picture = try XCTUnwrap(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: picture)
        let png = try XCTUnwrap(picture.representation(using: .png, properties: [:]))
        if let folder = ProcessInfo.processInfo.environment["SEEDSEEKER_RENDER_DIR"] {
            try png.write(to: URL(fileURLWithPath: folder).appendingPathComponent("\(name)-\(appearance.rawValue).png"))
        }
        return (host.fittingSize, png)
    }

    func testEverySituationOfTheSettingRowDraws() throws {
        let failed = GpuInfo(state: .failed, reason: .crashedLastRun)
        let rows: [(name: String, setting: GpuSetting)] = [
            ("off", GpuSetting(info: ready, status: .off, enabled: false, isSearching: false)),
            ("ready", GpuSetting(info: ready, status: .off, enabled: true, isSearching: false)),
            ("active", GpuSetting(info: ready, status: .init(state: .active), enabled: true, isSearching: true)),
            ("last-active", GpuSetting(info: ready, status: .init(state: .active), enabled: true, isSearching: false)),
            ("idle", GpuSetting(info: ready, status: .init(state: .idle, reason: .lowGain), enabled: true, isSearching: true)),
            ("failed", GpuSetting(info: failed, status: .off, enabled: true, isSearching: false)),
            ("check-failed", GpuSetting(info: ready, status: .init(state: .failed, reason: .checkFailed), enabled: true, isSearching: false)),
            ("unavailable", GpuSetting(info: .init(state: .unavailable, reason: .noAdapter), status: .off, enabled: true, isSearching: false)),
        ]
        let controller = SearchController(engine: ActiveGpuEngine())
        for appearance in [NSAppearance.Name.aqua, .darkAqua] {
            var pictures: [Data] = []
            var heights: [String: CGFloat] = [:]
            for row in rows {
                let drawn = try draw(GpuSettingRow(setting: row.setting, controller: controller),
                                     width: 220, name: row.name, appearance)
                pictures.append(drawn.pixels); heights[row.name] = drawn.size.height
            }
            XCTAssertEqual(Set(pictures).count, rows.count, "every situation looks different")
            let off = try XCTUnwrap(heights["off"]), ready = try XCTUnwrap(heights["ready"])
            XCTAssertLessThan(off, ready, "no status line while off")
            XCTAssertGreaterThan(try XCTUnwrap(heights["idle"]), ready, "a long line wraps rather than truncates")
            XCTAssertGreaterThan(try XCTUnwrap(heights["failed"]), ready + 20, "Try Again has a line of its own")
        }
    }

    func testTagAndNoteAppearInTheResultsPane() async throws {
        let suite = "GpuViewTests.\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let gpu = GpuController(engine: NamedGpuEngine(info: ready), defaults: defaults)
        let controller = SearchController(engine: ActiveGpuEngine(), gpu: gpu)
        func pane(_ name: String, _ appearance: NSAppearance.Name) throws -> (size: CGSize, pixels: Data) {
            try draw(VStack(alignment: .leading, spacing: 10) {
                ResultsStatusView(controller: controller, gpu: gpu).padding([.horizontal, .top])
                GpuIntroNote(controller: controller)
            }, width: 300, name: name, appearance)
        }
        let request = try SavedQuery(requirements: [
            try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand),
        ]).searchRequest()
        controller.start(request)
        let deadline = ContinuousClock.now + .seconds(10)
        while !(controller.showsGpuTag && gpu.info == ready) && ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(10))
        }
        XCTAssertTrue(controller.showsGpuTag)
        let tagged = try pane("results-tag", .aqua)
        _ = try pane("results-tag", .darkAqua)
        await controller.introduceGpu(after: .zero, defaults: defaults)
        let noted = try pane("results-note", .aqua)
        _ = try pane("results-note", .darkAqua)
        XCTAssertGreaterThan(noted.size.height, tagged.size.height + 30)
        controller.dismissGpuIntro()
        XCTAssertEqual(try pane("results-dismissed", .aqua).size.height, tagged.size.height,
                       "without the note the pane keeps no gap for it")
        controller.cancel()
        await controller.waitUntilSettled()
    }

    func testTheNoteComesAfterTwoSecondsInFront() async throws {
        let suite = "GpuViewTests.\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let gpu = GpuController(engine: NamedGpuEngine(info: ready), defaults: defaults)
        func host(inFront: Bool) -> (controller: SearchController, window: NSWindow) {
            let controller = SearchController(engine: ActiveGpuEngine(), gpu: gpu)
            let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 50, height: 50),
                                  styleMask: [.borderless], backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            window.contentView = NSHostingView(rootView: GpuIntroTrigger(controller: controller)
                .environment(\.appearsActive, inFront))
            return (controller, window)
        }
        let front = host(inFront: true), behind = host(inFront: false)
        let request = try SavedQuery(requirements: [
            try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand),
        ]).searchRequest()
        // The one behind waits first, so only being behind can hold it back.
        behind.controller.start(request)
        try await Task.sleep(for: .milliseconds(300))
        let started = ContinuousClock.now
        front.controller.start(request)
        while !front.controller.showsGpuIntro && started.duration(to: .now) < .seconds(10) {
            XCTAssertFalse(behind.controller.showsGpuIntro)
            try await Task.sleep(for: .milliseconds(20))
        }
        XCTAssertTrue(front.controller.showsGpuIntro)
        XCTAssertGreaterThanOrEqual(started.duration(to: .now), .seconds(2))
        XCTAssertTrue(GpuPersistence.isIntroSeen(defaults))
        XCTAssertFalse(behind.controller.showsGpuIntro)
        for host in [front, behind] {
            host.window.contentView = nil
            host.controller.cancel()
            await host.controller.waitUntilSettled()
        }
    }
}
