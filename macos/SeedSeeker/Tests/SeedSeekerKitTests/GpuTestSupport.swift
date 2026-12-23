import Foundation
import XCTest
@testable import SeedSeekerKit

/// Records every GPU call and answers from a script, without a GPU.
final class SpyGpuEngine: GpuEngine, @unchecked Sendable {
    enum Call: Equatable { case configure(URL?, enabled: Bool), setMode(Bool), info, retry }

    private let lock = NSLock()
    private var recorded: [Call] = []
    private var mainThreadCalls: [Call] = []
    private var answer: GpuInfo
    /// Runs inside `gpuInfo()`, for a probe that takes its time.
    private let probe: (@Sendable () -> Void)?

    init(info: GpuInfo = .unknown, probe: (@Sendable () -> Void)? = nil) {
        answer = info; self.probe = probe
    }

    var calls: [Call] { lock.withLock { recorded } }
    /// Calls that ran on the main thread, where a slow one would freeze the app.
    var callsOnMain: [Call] { lock.withLock { mainThreadCalls } }
    func answer(with info: GpuInfo) { lock.withLock { answer = info } }

    private func record(_ call: Call) {
        lock.withLock {
            recorded.append(call)
            if Thread.isMainThread { mainThreadCalls.append(call) }
        }
    }
    func gpuConfigure(stateDirectory: URL?, enabled: Bool) { record(.configure(stateDirectory, enabled: enabled)) }
    func gpuSetMode(enabled: Bool) -> Bool { record(.setMode(enabled)); return true }
    func gpuInfo() throws -> GpuInfo { record(.info); probe?(); return lock.withLock { answer } }
    func gpuRetry() { record(.retry) }
}

extension XCTestCase {
    /// A private defaults domain, removed when the test ends.
    @MainActor func scratchDefaults() throws -> UserDefaults {
        let suite = "SeedSeekerGpuTests.\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        addTeardownBlock { UserDefaults.standard.removePersistentDomain(forName: suite) }
        return defaults
    }

    @MainActor func waitUntil(_ what: String, file: StaticString = #filePath, line: UInt = #line,
                              _ condition: () async -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(10)
        while ContinuousClock.now < deadline {
            if await condition() { return }
            try await Task.sleep(for: .milliseconds(5))
        }
        XCTFail("Timed out waiting until \(what)", file: file, line: line)
    }
}
