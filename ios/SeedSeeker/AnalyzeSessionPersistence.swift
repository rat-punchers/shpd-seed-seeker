// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

/// Persisted Analyze tab context (without cached reports), matching the web app's
/// `SessionContext` storage capped at `AnalyzeModel.maxSessions`.
struct PersistedAnalyzeSession: Codable, Equatable {
    let seed: String
    let challenges: [String]
    let lorePages: Bool
    let trinket: String?
    let isResultsTab: Bool

    init(seed: String, challenges: [String], lorePages: Bool, trinket: String?, isResultsTab: Bool = false) {
        self.seed = seed
        self.challenges = challenges
        self.lorePages = lorePages
        self.trinket = trinket
        self.isResultsTab = isResultsTab
    }
}

enum AnalyzeSessionPersistence {
    static let sessionsKey = "analyzeOpenSessions"
    static let activeSeedKey = "analyzeActiveSeed"

    struct Snapshot: Codable {
        let sessions: [PersistedAnalyzeSession]
        let activeIndex: Int?
    }

    static func load(from defaults: UserDefaults, limit: Int) -> Snapshot? {
        guard let data = defaults.data(forKey: sessionsKey),
              let decoded = try? JSONDecoder().decode(Snapshot.self, from: data)
        else { return nil }
        let capped = Array(decoded.sessions.suffix(limit))
        guard !capped.isEmpty else { return nil }
        let offset = max(0, decoded.sessions.count - capped.count)
        let index = decoded.activeIndex.map { max(0, min(capped.count - 1, $0 - offset)) }
        return Snapshot(sessions: capped, activeIndex: index)
    }

    static func save(_ sessions: [PersistedAnalyzeSession], activeIndex: Int?, to defaults: UserDefaults, limit: Int) {
        let capped = Array(sessions.suffix(limit))
        if capped.isEmpty {
            defaults.removeObject(forKey: sessionsKey)
            return
        }
        let offset = max(0, sessions.count - capped.count)
        let adjusted = activeIndex.map { max(0, min(capped.count - 1, $0 - offset)) }
        let snapshot = Snapshot(sessions: capped, activeIndex: adjusted)
        if let data = try? JSONEncoder().encode(snapshot) {
            defaults.set(data, forKey: sessionsKey)
        }
    }
}
