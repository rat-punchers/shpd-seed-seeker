import Foundation

/// What the GPU is doing for one search, as `seedfinder_gpu_status` reports it.
public enum GpuState: Int64, Sendable {
    /// The mode is off.
    case off = 0
    /// Probing, compiling or checking. CPU workers are already searching.
    case starting = 1
    /// The GPU is screening this search.
    case active = 2
    /// The GPU works but is not used for this query.
    case idle = 3
    /// It should have worked and did not. The CPU took over.
    case failed = 4
    /// This machine or build has no usable GPU.
    case unavailable = 5
}

/// Why the GPU is idle, failed or unavailable. The raw values are the names
/// `gpu_info` uses; `gpu_status` sends the numeric `code` instead.
public enum GpuReason: String, CaseIterable, Sendable {
    case none
    case noFilters, lowGain
    case noAdapter, softwareOnly, notBuilt
    case initFailed, checkFailed, deviceLost, timedOut, crashedLastRun
    /// A reason a newer engine knows and this build does not.
    case unknown

    init(code: Int64) {
        self = switch code {
        case 0: .none
        case 1: .noFilters
        case 2: .lowGain
        case 10: .noAdapter
        case 11: .softwareOnly
        case 12: .notBuilt
        case 20: .initFailed
        case 21: .checkFailed
        case 22: .deviceLost
        case 23: .timedOut
        case 24: .crashedLastRun
        default: .unknown
        }
    }
}

public struct GpuStatus: Equatable, Sendable {
    public let state: GpuState
    public let reason: GpuReason

    public init(state: GpuState, reason: GpuReason = .none) {
        self.state = state; self.reason = reason
    }

    public static let off = GpuStatus(state: .off)

    /// Reads `[state, reason, screened, passed]`; the counters are not used. A
    /// state this build does not know reads as off, so a newer engine never
    /// puts a wrong claim on screen.
    init(values: [Int64]) {
        guard values.count >= 4, let state = GpuState(rawValue: values[0]) else { self = .off; return }
        self.init(state: state, reason: GpuReason(code: values[1]))
    }
}

/// What this machine's GPU is, from the `gpu_info` JSON.
public struct GpuInfo: Equatable, Sendable {
    public enum State: String, Sendable {
        case ready, unavailable, failed
        /// Not probed yet.
        case unknown
    }
    public let state: State
    public let reason: GpuReason
    /// Already cleaned for display by the engine; nil when it has no name.
    public let deviceName: String?

    public init(state: State, reason: GpuReason = .none, deviceName: String? = nil) {
        self.state = state; self.reason = reason; self.deviceName = deviceName
    }

    public static let unknown = GpuInfo(state: .unknown)

    /// A state this build does not know reads as `unknown`, which shows nothing.
    public static func decode(_ packet: Data) throws -> GpuInfo {
        guard let document = (try? JSONSerialization.jsonObject(with: packet)) as? [String: Any],
              let state = document["state"] as? String else { throw SeedFinderEngineError.invalidResponse }
        let reason = (document["reason"] as? String).map { GpuReason(rawValue: $0) ?? .unknown }
        let name = (document["deviceName"] as? String).flatMap { $0.isEmpty ? nil : $0 }
        return GpuInfo(state: State(rawValue: state) ?? .unknown, reason: reason ?? .none,
                       deviceName: name)
    }
}
