import Foundation
import XCTest
@testable import SeedSeekerKit

/// The engine's codes and JSON, including ones from an engine newer than this app.
final class GpuStatusTests: XCTestCase {
    func testStatusReadsEveryStateAndReasonCode() {
        let states: [(Int64, GpuState)] = [(0, .off), (1, .starting), (2, .active), (3, .idle), (4, .failed), (5, .unavailable)]
        for (code, state) in states { XCTAssertEqual(GpuStatus(values: [code, 0, 0, 0]).state, state) }
        let reasons: [(Int64, GpuReason)] = [
            (0, .none), (1, .noFilters), (2, .lowGain), (10, .noAdapter), (11, .softwareOnly), (12, .notBuilt),
            (20, .initFailed), (21, .checkFailed), (22, .deviceLost), (23, .timedOut), (24, .crashedLastRun),
        ]
        for (code, reason) in reasons { XCTAssertEqual(GpuStatus(values: [4, code, 0, 0]).reason, reason) }
        XCTAssertEqual(Set(reasons.map(\.1)).union([.unknown]), Set(GpuReason.allCases))
        XCTAssertEqual(GpuStatus(values: [2, 0, 4_096, 12]),
                       GpuStatus(state: .active, reason: .none, screened: 4_096, passed: 12))
    }

    func testUnknownStatusCodesAreSafe() {
        XCTAssertEqual(GpuStatus(values: [6, 22, 9, 9]), .off, "an unknown state reads as off")
        XCTAssertEqual(GpuStatus(values: [-1, 0, 0, 0]), .off)
        XCTAssertEqual(GpuStatus(values: []), .off)
        XCTAssertEqual(GpuStatus(values: [4, 99, 0, 0]), GpuStatus(state: .failed, reason: .unknown))
    }

    func testInfoReadsTheDocumentedJSON() throws {
        func decode(_ text: String) throws -> GpuInfo { try GpuInfo.decode(Data(text.utf8)) }
        XCTAssertEqual(try decode(#"{"state":"ready","reason":null,"deviceName":"Apple M4 Pro","backend":"metal"}"#),
                       GpuInfo(state: .ready, deviceName: "Apple M4 Pro", backend: "metal"))
        XCTAssertEqual(try decode(#"{"state":"unknown","reason":null,"deviceName":null,"backend":null}"#), .unknown)
        XCTAssertEqual(try decode(#"{"state":"unavailable","reason":"noAdapter","deviceName":null,"backend":null}"#),
                       GpuInfo(state: .unavailable, reason: .noAdapter))
        for reason in GpuReason.allCases where reason != .none && reason != .unknown {
            XCTAssertEqual(try decode(#"{"state":"failed","reason":"\#(reason.rawValue)"}"#).reason, reason)
        }
        // A newer engine, an empty name, and answers that are not this document.
        XCTAssertEqual(try decode(#"{"state":"warming","reason":null}"#).state, .unknown)
        XCTAssertEqual(try decode(#"{"state":"failed","reason":"overheated"}"#).reason, .unknown)
        XCTAssertNil(try decode(#"{"state":"ready","deviceName":""}"#).deviceName)
        XCTAssertThrowsError(try decode("[]"))
        XCTAssertThrowsError(try decode(#"{"reason":null}"#))
        XCTAssertThrowsError(try decode("not json"))
    }

    /// The linked engine, with the GPU never switched on in this process.
    func testLinkedEngineAnswersWithoutTouchingTheGpu() async throws {
        let engine = ProductionSeedFinderEngine()
        XCTAssertTrue(engine.gpuSetMode(enabled: false))
        XCTAssertNoThrow(try engine.gpuInfo())
        let request = try SearchRequest(requirements: [ItemRequirement(key: 1, item: nil, upgrade: 0, kind: .ring, upgradeMatch: .any)],
                                        maximumDepth: 1)
        let session = try await engine.startResumedSearch(request, resumeFrom: 0, scanLen: 16, workers: 1)
        let status = await session.gpuStatus()
        XCTAssertEqual(status, .off)
        await session.close()
        let closed = await session.gpuStatus()
        XCTAssertEqual(closed, .off, "a closed session repeats its last answer")
    }
}
