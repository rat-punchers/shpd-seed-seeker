import CSeedFinder
import Foundation

public enum SeedFinderEngineError: Error, LocalizedError, Sendable {
    case invalidArgument, internalFailure, unknownHandle, invalidResponse
    public var errorDescription: String? {
        switch self {
        case .invalidArgument: "The engine rejected the request"
        case .internalFailure: "The native engine failed"
        case .unknownHandle: "The native search session is closed"
        case .invalidResponse: "The native engine returned an invalid response"
        }
    }
}

public protocol SeedFinderSearchSession: Sendable {
    func poll(_ maximum: Int) async throws -> [SeedResult]
    func status() async throws -> SearchStatus
    func resumeHint() async throws -> ResumeHint
    /// What the GPU is doing for this search. Never an error: a GPU problem
    /// must not fail a search, so a failed read repeats the last answer.
    func gpuStatus() async -> GpuStatus
    func cancel() async
    func close() async
}

extension SeedFinderSearchSession {
    public func gpuStatus() async -> GpuStatus { .off }
}

public protocol SeedFinderEngine: Sendable {
    /// `workers` is how many search threads to spawn; the engine clamps it to
    /// the host's parallelism and takes 0 as "every available core". It is a
    /// property of this machine, not of the query, so it travels beside the
    /// request rather than inside it.
    func startSearch(_ request: SearchRequest, workers: Int) async throws -> any SeedFinderSearchSession
    func startResumedSearch(_ request: SearchRequest, resumeFrom: Int64, scanLen: Int64, workers: Int) async throws -> any SeedFinderSearchSession
    func filterSeeds(_ request: SearchRequest, seeds: [String]) async throws -> [String]
    func filterRecipes(_ request: SearchRequest, base: SearchRequest, recipes: [SeedResult]) async throws -> [SeedResult]
    func scoutSeed(_ seed: String, challenges: Int) async throws -> ScoutWorld
}

extension SeedFinderEngine {
    public func filterRecipes(_ request: SearchRequest, base: SearchRequest, recipes: [SeedResult]) async throws -> [SeedResult] {
        try await filterSeeds(request, seeds: recipes.map(\.seed)).map { SeedResult(seed: $0, matchedRequirements: request.slotCount) }
    }
}

/// The process-wide GPU setting. One GPU serves every search, so these calls
/// belong to no session. All of them are synchronous; `GpuController` decides
/// which thread each one runs on.
public protocol GpuEngine: Sendable {
    /// Call once at launch. Does not touch the GPU. `stateDirectory` is an
    /// existing private directory for the crash marker; nil disables it.
    func gpuConfigure(stateDirectory: URL?, enabled: Bool)
    /// Applies at once, also to a running search. Turning the GPU off waits up
    /// to 250 ms for submitted work; false means some is still running.
    @discardableResult func gpuSetMode(enabled: Bool) -> Bool
    /// Probes on the first call while enabled, which can take seconds: never
    /// call it on the main thread. While disabled it answers from cache.
    func gpuInfo() throws -> GpuInfo
    /// Forgets every failure except a failed result check, so the next use
    /// probes again.
    func gpuRetry()
}

private func ffiError(_ code: Int32) -> SeedFinderEngineError {
    switch code { case -1: .invalidArgument; case -3: .unknownHandle; default: .internalFailure }
}

/// Narrows a worker count to the FFI's `uint32_t`. A negative or absurd value
/// cannot be expressed there, and 0 already means "every available core", so
/// anything out of range becomes that rather than trapping.
private func ffiWorkers(_ workers: Int) -> UInt32 {
    guard workers > 0, let count = UInt32(exactly: workers) else { return 0 }
    return count
}

private func copiedPacket(_ pointer: UnsafeMutablePointer<UInt8>?, _ length: Int) throws -> Data {
    guard let pointer else { throw SeedFinderEngineError.invalidResponse }
    defer { seedfinder_buffer_free(pointer, length) }
    return Data(bytes: pointer, count: length)
}

/// Runs one out-buffer FFI call and copies its packet out, mapping the return
/// code to a `SeedFinderEngineError`. The entry points that use this — the
/// results, share, seed-code and engine-info codecs — only transform
/// bytes, so like the other document helpers they stay synchronous.
func enginePacket(
    _ call: (UnsafeMutablePointer<UnsafeMutablePointer<UInt8>?>?, UnsafeMutablePointer<Int>?) -> Int32
) throws -> Data {
    var pointer: UnsafeMutablePointer<UInt8>?
    var length = 0
    let code = call(&pointer, &length)
    guard code == 0 else { throw ffiError(code) }
    return try copiedPacket(pointer, length)
}

/// Which items of a scouted world explain a query's requirements, decided by
/// the engine rather than re-derived: `seedfinder_scout_matches` runs the same
/// maximum-partial-assignment the matcher uses, so the marks agree with the
/// search that produced the seed.
///
/// Like the other document helpers this is synchronous and outside `SeedFinderEngine`:
/// the selection is the engine's whatever engine ran the search.
public struct ScoutMatches: Sendable {
    /// Indices into the scouted world's item list, in the order
    /// `scoutSeed(_:challenges:)` returns it.
    public let matched: Set<Int>
    /// The subset of `matched` an Arcane Resin requirement consumes as resin
    /// donors rather than keeps. Empty without resin, and for engines whose
    /// envelope predates the key.
    public let resinDonors: Set<Int>
    /// Items the query forbids every requirement to use — the Blacksmith's
    /// rewards while Smith rewards are excluded — so none is in `matched`.
    /// Empty for engines whose envelope predates the key.
    public let excluded: Set<Int>
    public let transmutedTrinkets: Set<Int>
    public let transmutedArtifacts: [Int: Set<Int>]
    /// How many conditions the marks satisfy, and how many there are. An
    /// alternative group is one slot however many members it has; a
    /// combined-level group counts once, its contributing items are all
    /// marked when it reaches its total, and items serving a short group are
    /// not marked at all.
    public let matchedRequirements: Int
    public let totalRequirements: Int

    public init(matched: Set<Int>, matchedRequirements: Int, totalRequirements: Int, transmutedTrinkets: Set<Int> = [], transmutedArtifacts: [Int: Set<Int>] = [:], resinDonors: Set<Int> = [], excluded: Set<Int> = []) {
        self.matched = matched
        self.resinDonors = resinDonors.intersection(matched)
        self.excluded = excluded
        self.transmutedTrinkets = transmutedTrinkets
        self.transmutedArtifacts = transmutedArtifacts
        self.matchedRequirements = matchedRequirements
        self.totalRequirements = totalRequirements
    }

    /// Marks the world identified by `request` — the very SSQ2 packet the
    /// scout call took, so both describe the same world — against the query
    /// document in `query`.
    public static func mark(_ request: Data, query: Data) throws -> ScoutMatches {
        let packet = try enginePacket { out, length in
            request.withUnsafeBytes { requestBytes in
                query.withUnsafeBytes { queryBytes in
                    seedfinder_scout_matches(
                        requestBytes.bindMemory(to: UInt8.self).baseAddress, requestBytes.count,
                        queryBytes.bindMemory(to: UInt8.self).baseAddress, queryBytes.count,
                        out, length)
                }
            }
        }
        return try decode(packet)
    }

    /// Reads the engine's scout-matches envelope. Keys added after the first
    /// release (`resinDonors`, `excluded`, `transmutedTrinkets`, `transmutedArtifacts`)
    /// decode as empty when an older engine leaves them out.
    static func decode(_ packet: Data) throws -> ScoutMatches {
        guard let document = (try? JSONSerialization.jsonObject(with: packet)) as? [String: Any],
              let matched = document["matched"] as? [Int],
              let matchedRequirements = document["matchedRequirements"] as? Int,
              let totalRequirements = document["totalRequirements"] as? Int else {
            throw SeedFinderEngineError.invalidResponse
        }
        var artifacts: [Int: Set<Int>] = [:]
        for entry in document["transmutedArtifacts"] as? [[String: Int]] ?? [] {
            if let depth = entry["depth"], let index = entry["index"] { artifacts[depth, default: []].insert(index) }
        }
        return ScoutMatches(matched: Set(matched), matchedRequirements: matchedRequirements,
                            totalRequirements: totalRequirements, transmutedTrinkets: Set(document["transmutedTrinkets"] as? [Int] ?? []), transmutedArtifacts: artifacts,
                            resinDonors: Set(document["resinDonors"] as? [Int] ?? []),
                            excluded: Set(document["excluded"] as? [Int] ?? []))
    }

    /// Marks the world `seed` generates under `challenges` against `query`.
    public static func mark(seed: String, challenges: Int, query: SearchRequest) throws -> ScoutMatches {
        try mark(ScoutCodec.encodeRequest(seed: seed, challenges: challenges, query: query),
                 query: QueryDocument.encode(query))
    }
}

public struct ProductionSeedFinderEngine: SeedFinderEngine {
    public init() {}

    public func startSearch(_ request: SearchRequest, workers: Int) async throws -> any SeedFinderSearchSession {
        let encoded = try QueryDocument.encode(request)
        let count = ffiWorkers(workers)
        let handle: Int64 = await Task.detached {
            encoded.withUnsafeBytes { bytes in seedfinder_start_search(bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count, count) }
        }.value
        guard handle != 0 else { throw SeedFinderEngineError.invalidArgument }
        return NativeSearchSession(handle: handle, requirementCount: request.slotCount)
    }

    public func startResumedSearch(_ request: SearchRequest, resumeFrom: Int64, scanLen: Int64, workers: Int) async throws -> any SeedFinderSearchSession {
        let encoded = try QueryDocument.encode(request)
        let count = ffiWorkers(workers)
        let handle: Int64 = await Task.detached {
            encoded.withUnsafeBytes { bytes in
                seedfinder_start_resumed_search(bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count,
                                                UInt64(bitPattern: resumeFrom), UInt64(bitPattern: scanLen), count)
            }
        }.value
        guard handle != 0 else { throw SeedFinderEngineError.invalidArgument }
        return NativeSearchSession(handle: handle, requirementCount: request.slotCount)
    }

    public func filterSeeds(_ request: SearchRequest, seeds: [String]) async throws -> [String] {
        guard !seeds.isEmpty else { return [] }
        let encoded = try QueryDocument.encode(request)
        let values: [UInt64] = try seeds.map { seed in
            guard let parsed = SeedCode.parse(seed) else { throw SeedFinderEngineError.invalidArgument }
            return UInt64(parsed.value)
        }
        let count = request.slotCount
        let packet: Data = try await Task.detached {
            var pointer: UnsafeMutablePointer<UInt8>?
            var length = 0
            let code = encoded.withUnsafeBytes { requestBytes in
                values.withUnsafeBufferPointer { seedValues in
                    seedfinder_filter_seeds(requestBytes.bindMemory(to: UInt8.self).baseAddress, requestBytes.count,
                                            seedValues.baseAddress, seedValues.count, &pointer, &length)
                }
            }
            guard code == 0 else { throw ffiError(code) }
            return try copiedPacket(pointer, length)
        }.value
        return try ResultCodec.decode(packet, requirementCount: count).map(\.seed)
    }

    public func filterRecipes(_ request: SearchRequest, base: SearchRequest, recipes: [SeedResult]) async throws -> [SeedResult] {
        let seeds = recipes.map(\.seed)
        guard !seeds.isEmpty else { return [] }
        let encoded = try JSONSerialization.data(withJSONObject: [
            "query": try JSONSerialization.jsonObject(with: QueryDocument.encode(request)),
            "base_query": try JSONSerialization.jsonObject(with: QueryDocument.encode(base)),
            "trinkets": recipes.map { $0.selectedTrinket as Any? ?? NSNull() },
        ])
        let values: [UInt64] = try seeds.map { seed in
            guard let parsed = SeedCode.parse(seed) else { throw SeedFinderEngineError.invalidArgument }
            return UInt64(parsed.value)
        }
        let count = request.slotCount
        let packet: Data = try await Task.detached {
            var pointer: UnsafeMutablePointer<UInt8>?
            var length = 0
            let code = encoded.withUnsafeBytes { requestBytes in
                values.withUnsafeBufferPointer { seedValues in
                    seedfinder_filter_seeds(requestBytes.bindMemory(to: UInt8.self).baseAddress, requestBytes.count,
                                            seedValues.baseAddress, seedValues.count, &pointer, &length)
                }
            }
            guard code == 0 else { throw ffiError(code) }
            return try copiedPacket(pointer, length)
        }.value
        return try ResultCodec.decode(packet, requirementCount: count)
    }

    public func scoutSeed(_ seed: String, challenges: Int = 0) async throws -> ScoutWorld {
        try await scoutSeed(seed, challenges: challenges, query: nil, trinket: nil)
    }

    public func scoutSeed(_ seed: String, challenges: Int, query: SearchRequest?, trinket: String?) async throws -> ScoutWorld {
        let request = try ScoutCodec.encodeRequest(seed: seed, challenges: challenges, query: query, trinket: trinket)
        let packet: Data = try await Task.detached {
            var pointer: UnsafeMutablePointer<UInt8>?
            var length = 0
            let code = request.withUnsafeBytes { bytes in
                seedfinder_scout(bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count, &pointer, &length)
            }
            guard code == 0 else { throw ffiError(code) }
            return try copiedPacket(pointer, length)
        }.value
        // The manifest says which items the run holds and the gem block says
        // what its rings look like; SSC5 also carries the trinket deck and
        // generated floor feelings, so the decoded world is already whole.
        let world = try ScoutCodec.decode(packet)
        guard world.seed == seed else { throw SeedFinderEngineError.invalidResponse }
        return world
    }
}

extension ProductionSeedFinderEngine: GpuEngine {
    /// The iOS Simulator has no GPU the engine can use, and must never try: its
    /// Metal aborts the whole process ("not supported in the simulator") when
    /// wgpu opens a device, instead of returning an error the engine could
    /// handle. So the mode never leaves off there.
    #if targetEnvironment(simulator)
    private static let hasUsableMetal = false
    #else
    private static let hasUsableMetal = true
    #endif

    public func gpuConfigure(stateDirectory: URL?, enabled: Bool) {
        let path = Array((stateDirectory?.path ?? "").utf8)
        _ = path.withUnsafeBufferPointer { bytes in
            seedfinder_gpu_configure(bytes.baseAddress, bytes.count, enabled && Self.hasUsableMetal ? 1 : 0)
        }
    }

    @discardableResult public func gpuSetMode(enabled: Bool) -> Bool {
        seedfinder_gpu_set_mode(enabled && Self.hasUsableMetal ? 1 : 0) == 0
    }

    public func gpuInfo() throws -> GpuInfo {
        guard Self.hasUsableMetal else { return GpuInfo(state: .unavailable, reason: .noAdapter) }
        return try GpuInfo.decode(enginePacket { out, length in seedfinder_gpu_info(out, length) })
    }

    public func gpuRetry() { _ = seedfinder_gpu_retry() }
}

private final class NativeSearchSession: SeedFinderSearchSession, @unchecked Sendable {
    private let handle: Int64
    private let requirementCount: Int
    private let lock = NSLock()
    private var closed = false
    private var lastGpuStatus = GpuStatus.off
    init(handle: Int64, requirementCount: Int) { self.handle = handle; self.requirementCount = requirementCount }

    private func activeHandle() throws -> Int64 {
        lock.lock(); defer { lock.unlock() }
        guard !closed else { throw SeedFinderEngineError.unknownHandle }
        return handle
    }
    private func markClosed() -> Bool {
        lock.lock(); defer { lock.unlock() }
        let wasOpen = !closed; closed = true
        return wasOpen
    }
    func poll(_ maximum: Int) async throws -> [SeedResult] {
        guard (1...1024).contains(maximum) else { throw SeedFinderEngineError.invalidArgument }
        let handle = try activeHandle(), count = requirementCount
        let packet: Data = try await Task.detached {
            var pointer: UnsafeMutablePointer<UInt8>?; var length = 0
            let code = seedfinder_poll(handle, UInt32(maximum), &pointer, &length)
            guard code == 0 else { throw ffiError(code) }
            return try copiedPacket(pointer, length)
        }.value
        return try ResultCodec.decode(packet, requirementCount: count)
    }
    func status() async throws -> SearchStatus {
        let handle = try activeHandle()
        return try await Task.detached {
            var values = [Int64](repeating: 0, count: 5)
            let code = seedfinder_status(handle, &values)
            guard code == 0 else { throw ffiError(code) }
            guard let state = SearchState(rawValue: Int(values[0])) else { throw SeedFinderEngineError.invalidResponse }
            let probability = Double(bitPattern: UInt64(bitPattern: values[4]))
            guard probability.isNaN || (probability.isFinite && (0...1).contains(probability)) else { throw SeedFinderEngineError.invalidResponse }
            return SearchStatus(state: state, scannedSeeds: max(0, values[1]), totalSeeds: max(0, values[2]), errorCode: values[3], matchProbability: probability)
        }.value
    }
    func gpuStatus() async -> GpuStatus {
        await Task.detached {
            var values = [Int64](repeating: 0, count: 4)
            let read = (try? self.activeHandle()).map { seedfinder_gpu_status($0, &values) == 0 } ?? false
            return self.lock.withLock {
                if read { self.lastGpuStatus = GpuStatus(values: values) }
                return self.lastGpuStatus
            }
        }.value
    }
    func resumeHint() async throws -> ResumeHint {
        let handle = try activeHandle()
        return try await Task.detached {
            var values = [Int64](repeating: 0, count: 2)
            let code = seedfinder_resume_hint(handle, &values)
            guard code == 0 else { throw ffiError(code) }
            return ResumeHint(position: values[0], remaining: values[1])
        }.value
    }
    func cancel() async {
        guard let handle = try? activeHandle() else { return }
        await Task.detached { seedfinder_cancel(handle) }.value
    }
    func close() async {
        if markClosed() { await Task.detached { seedfinder_close(self.handle) }.value }
    }
    deinit {
        if markClosed() {
            let handle = handle
            Task.detached { seedfinder_close(handle) }
        }
    }
}
