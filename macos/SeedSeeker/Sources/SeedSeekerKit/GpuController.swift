import Foundation
import Observation

/// The app's side of the process-wide GPU setting: applies the saved switch,
/// and knows what this machine's GPU is once something has needed to ask.
///
/// The engine calls behind it can take from 250 ms to many seconds, so they
/// run on queues of their own. The two exceptions are documented on
/// `suspendForBackground()` and `resumeFromBackground()`.
@MainActor @Observable
public final class GpuController {
    /// There is one GPU setting per process, whatever the number of windows.
    public static let shared = GpuController()

    public private(set) var info = GpuInfo.unknown

    /// Where the engine keeps its crash marker. Neither app is certain to have
    /// created this folder before, macOS in particular.
    public static var stateDirectory: URL {
        URL.applicationSupportDirectory.appendingPathComponent("SeedSeeker", isDirectory: true)
    }

    @ObservationIgnored private let calls: GpuCalls
    @ObservationIgnored let defaults: UserDefaults
    @ObservationIgnored private var latestLoad = 0
    /// Set once something has asked for the info, so an answer the background
    /// stop interrupted is asked for again on return.
    @ObservationIgnored private var infoWanted = false

    public init(engine: any GpuEngine = ProductionSeedFinderEngine(), defaults: UserDefaults = .standard) {
        calls = GpuCalls(engine: engine)
        self.defaults = defaults
    }

    /// Call once at launch, before anything can resume a search: until then the
    /// engine leaves the GPU alone. This does not touch the GPU, so it is safe
    /// on the main thread.
    public func configure(stateDirectory: URL = GpuController.stateDirectory) {
        let created: Void? = try? FileManager.default.createDirectory(
            at: stateDirectory, withIntermediateDirectories: true)
        calls.configure(stateDirectory: created == nil ? nil : stateDirectory,
                        enabled: GpuPersistence.isEnabled(defaults))
    }

    /// The user moved the switch. Also marks the intro note as seen: someone
    /// who found the switch does not need to be told about it.
    public func setEnabled(_ enabled: Bool) {
        defaults.set(enabled, forKey: GpuPersistence.defaultsKey)
        defaults.set(true, forKey: GpuPersistence.introSeenKey)
        calls.setMode(enabled: enabled)
        loadInfo()
    }

    /// Asks what this machine's GPU is. Call it when a search starts and, on
    /// iOS, when the settings open; not at launch, because the first call
    /// probes the GPU. Repeated calls answer from the engine's cache.
    public func loadInfo() {
        infoWanted = true
        load(retrying: false)
    }

    /// `Try Again`: forgets the failure, then probes once more.
    public func retry() {
        infoWanted = true
        info = .unknown
        load(retrying: true)
    }

    private func load(retrying: Bool) {
        latestLoad += 1
        let load = latestLoad
        calls.info(retrying: retrying) { answer in
            Task { @MainActor in
                // Only the newest answer counts, and a failed read keeps the last one.
                guard load == self.latestLoad, let answer, answer != self.info else { return }
                self.info = answer
            }
        }
    }

    /// Stops all GPU work before returning, waiting up to 250 ms for what is
    /// already submitted. Deliberately synchronous: iOS kills an app that uses
    /// Metal in the background. Work still running after that wait fails in the
    /// engine's normal way and the CPU takes over.
    public func suspendForBackground() {
        calls.suspend()
    }

    /// Puts the saved mode back. Synchronous so a search resumed right after it
    /// finds the GPU on; unlike turning it off, turning it on never waits.
    public func resumeFromBackground() {
        guard calls.resume(enabled: GpuPersistence.isEnabled(defaults)) else { return }
        if infoWanted && info.state == .unknown { loadInfo() }
    }
}

/// Runs the engine's GPU calls in order and off the main thread.
///
/// Mode changes and info reads have separate queues: a first probe may take
/// seconds, and switching the GPU off has to interrupt it, not wait behind it.
private final class GpuCalls: @unchecked Sendable {
    private let engine: any GpuEngine
    private let modeQueue = DispatchQueue(label: "dev.seedseeker.gpu.mode", qos: .userInitiated)
    private let infoQueue = DispatchQueue(label: "dev.seedseeker.gpu.info", qos: .userInitiated)
    /// Held across each mode call, so a queued "on" can never land after the
    /// background stop: it either finished before, or sees `suspended`.
    private let modeLock = NSLock()
    private let stateLock = NSLock()
    private var suspended = false

    init(engine: any GpuEngine) { self.engine = engine }

    func configure(stateDirectory: URL?, enabled: Bool) {
        engine.gpuConfigure(stateDirectory: stateDirectory, enabled: enabled)
    }

    func setMode(enabled: Bool) {
        modeQueue.async { self.apply(enabled: enabled) }
    }

    /// Goes through the mode queue first, so an info read asked for after a
    /// mode change also runs after it.
    func info(retrying: Bool, completion: @escaping @Sendable (GpuInfo?) -> Void) {
        modeQueue.async {
            self.infoQueue.async {
                if retrying { self.engine.gpuRetry() }
                completion(try? self.engine.gpuInfo())
            }
        }
    }

    func suspend() {
        stateLock.withLock { suspended = true }
        apply(enabled: false)
    }

    /// False when nothing was suspended, which leaves the mode alone.
    func resume(enabled: Bool) -> Bool {
        let wasSuspended = stateLock.withLock {
            defer { suspended = false }
            return suspended
        }
        if wasSuspended && enabled { apply(enabled: true) }
        return wasSuspended
    }

    private func apply(enabled: Bool) {
        modeLock.withLock {
            let allowed = stateLock.withLock { !suspended }
            engine.gpuSetMode(enabled: enabled && allowed)
        }
    }
}
