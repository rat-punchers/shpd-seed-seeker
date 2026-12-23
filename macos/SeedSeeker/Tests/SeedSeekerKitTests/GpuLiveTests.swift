import Foundation
import XCTest
@testable import SeedSeekerKit

/// The whole path on this machine's real GPU, from the saved switch to the tag.
/// Opt-in, because CI machines may have none: `SEEDSEEKER_GPU_TESTS=1 swift test`.
@MainActor
final class GpuLiveTests: XCTestCase {
    func testTheSwitchWorksDuringARealSearch() async throws {
        try XCTSkipUnless(ProcessInfo.processInfo.environment["SEEDSEEKER_GPU_TESTS"] == "1", "opt-in")
        let engine = ProductionSeedFinderEngine()
        defer { engine.gpuSetMode(enabled: false) }
        let state = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: state) }
        let gpu = GpuController(engine: engine, defaults: try scratchDefaults())
        gpu.configure(stateDirectory: state)
        let controller = SearchController(engine: engine, gpu: gpu)
        // Four named trinkets: the kind of query the GPU helps with most.
        let trinkets = try ["eye_of_newt", "dimensional_sundial", "mossy_clump", "mimic_tooth"].enumerated().map {
            try ItemRequirement(key: Int64($0.offset + 1), item: ItemCatalog.findById($0.element), upgrade: 0,
                                kind: .trinket, upgradeMatch: .any)
        }
        // The rest makes matches rare, so the search outlasts the test.
        let rare = [try ItemRequirement(key: 5, item: ItemCatalog.findById("ring_wealth"), upgrade: 4, kind: .ring),
                    try ItemRequirement(key: 6, item: ItemCatalog.findById("plate_armor"), upgrade: 3, kind: .armor)]
        controller.start(try SavedQuery(requirements: trinkets + rare).searchRequest(), workers: 2)
        try await waitUntil("the GPU is on the search") { controller.showsGpuTag }
        try await waitUntil("the device is named") { gpu.info.state == .ready }
        print("live: \(gpu.info), \(NumberFormat.seedRate(controller.seedsPerSecond)) seeds/s")
        controller.setGpuEnabled(false)
        try await waitUntil("the tag leaves with the switch") { controller.gpuStatus.state == .off }
        XCTAssertTrue(controller.isRunning)
        controller.setGpuEnabled(true)
        try await waitUntil("the tag returns") { controller.showsGpuTag }
        gpu.suspendForBackground()
        try await waitUntil("a background stop reads as off") { controller.gpuStatus.state == .off }
        gpu.resumeFromBackground()
        try await waitUntil("the GPU is back") { controller.showsGpuTag }
        try await Task.sleep(for: .seconds(1))
        print("live: \(NumberFormat.seedRate(controller.seedsPerSecond)) seeds/s at the end")
        controller.cancel()
        await controller.waitUntilSettled()
        XCTAssertEqual(controller.state, .cancelled)
    }
}
