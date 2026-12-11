// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import Observation
import SeedSeekerKit
import UIKit

@MainActor @Observable
final class AnalyzeModel {
    static let maxSessions = 10

    var sessions: [AnalyzeSession] = []
    var activeID: AnalyzeSession.ID?
    var seedDraft = ""
    var screenshotScan: ScreenshotScan?
    private var scanGeneration = 0
    private var scanTask: Task<Void, Never>?
    private let defaults: UserDefaults?

    init(defaults: UserDefaults? = .standard, restoreSaved: Bool = false) {
        self.defaults = defaults
        if restoreSaved, let defaults,
           let snapshot = AnalyzeSessionPersistence.load(from: defaults, limit: Self.maxSessions) {
            sessions = snapshot.sessions.map {
                AnalyzeSession(
                    seed: $0.seed, challenges: $0.challenges, lorePages: $0.lorePages,
                    trinket: $0.trinket, isResultsTab: $0.isResultsTab
                )
            }
            if let index = snapshot.activeIndex, sessions.indices.contains(index) {
                activeID = sessions[index].id
            } else {
                activeID = sessions.last?.id
            }
            active?.load { [weak self] in self?.persist() }
        }
    }

    var active: AnalyzeSession? {
        sessions.first { $0.id == activeID } ?? sessions.last
    }

    var openSeedCodes: Set<String> {
        Set(sessions.map(\.displaySeedCode))
    }

    func select(_ id: AnalyzeSession.ID) {
        activeID = id
        if let session = active, session.report == nil, !session.loading,
           session.error == nil, !session.cancelled {
            session.load { [weak self] in self?.persist() }
        }
        persist()
    }

    func open(
        seeds: [String],
        challenges: [String] = [],
        lorePages: Bool = false,
        trinket: String? = nil,
        queryJSON: Data? = nil
    ) {
        for seed in seeds {
            let formatted = SeedCode.formatInput(seed)
            if let existing = sessions.first(where: {
                !$0.isResultsTab && ($0.seedInput == formatted || $0.report?.seed.code == formatted)
            }) {
                activeID = existing.id
                let needsReload = !existing.hasSameContext(
                    challenges: challenges, lorePages: lorePages, trinket: trinket, queryJSON: queryJSON
                ) || existing.error != nil || existing.cancelled || (existing.report == nil && !existing.loading)
                if needsReload {
                    existing.replace(
                        seed: formatted, challenges: challenges, lorePages: lorePages,
                        trinket: trinket, queryJSON: queryJSON
                    ) { [weak self] in self?.persist() }
                }
                continue
            }
            let session = AnalyzeSession(
                seed: formatted, challenges: challenges, lorePages: lorePages,
                trinket: trinket, queryJSON: queryJSON
            )
            appendSession(session)
            session.load { [weak self] in self?.persist() }
        }
        persist()
    }

    /// Opens or updates the shared Finder-results tab in place.
    func openResult(seed: String, challenges: [String], trinket: String?, queryJSON: Data?) {
        let formatted = SeedCode.formatInput(seed)
        if let existing = sessions.first(where: \.isResultsTab) {
            activeID = existing.id
            let sameSeed = existing.seedInput == formatted || existing.report?.seed.code == formatted
            let sameContext = existing.hasSameContext(
                challenges: challenges, lorePages: existing.lorePages, trinket: trinket, queryJSON: queryJSON
            )
            if !sameSeed || !sameContext || existing.error != nil || existing.cancelled || (existing.report == nil && !existing.loading) {
                existing.replace(
                    seed: formatted, challenges: challenges, lorePages: existing.lorePages,
                    trinket: trinket, queryJSON: queryJSON
                ) { [weak self] in self?.persist() }
            }
        } else {
            let session = AnalyzeSession(
                seed: formatted, challenges: challenges, trinket: trinket,
                queryJSON: queryJSON, isResultsTab: true
            )
            appendSession(session)
            session.load { [weak self] in self?.persist() }
        }
        persist()
    }

    func openLink(_ link: AnalyzeSeedLink) {
        open(seeds: [link.seed], challenges: link.challenges, lorePages: link.lorePages, trinket: link.trinket)
    }

    func openDraft() {
        let seed = SeedCode.formatInput(seedDraft)
        guard SeedCode.isScoutable(seed) else { return }
        open(seeds: [seed])
        seedDraft = ""
    }

    func close(_ id: AnalyzeSession.ID) {
        guard let index = sessions.firstIndex(where: { $0.id == id }) else { return }
        sessions[index].cancel()
        sessions.remove(at: index)
        if activeID == id {
            if sessions.indices.contains(index) {
                activeID = sessions[index].id
            } else if index > 0, sessions.indices.contains(index - 1) {
                activeID = sessions[index - 1].id
            } else {
                activeID = nil
            }
        }
        if let current = active, current.report == nil, !current.loading,
           current.error == nil, !current.cancelled {
            current.load { [weak self] in self?.persist() }
        }
        persist()
    }

    func persist() {
        guard let defaults else { return }
        let activeIndex = activeID.flatMap { id in sessions.firstIndex { $0.id == id } }
        AnalyzeSessionPersistence.save(
            sessions.map { $0.persistedContext() },
            activeIndex: activeIndex,
            to: defaults,
            limit: Self.maxSessions
        )
    }

    func beginScreenshot(_ image: UIImage, autoAnalyzeSingle: Bool = false) {
        scanTask?.cancel()
        scanGeneration += 1
        let current = scanGeneration
        screenshotScan = .reading
        scanTask = Task {
            do {
                let seeds = try await SeedOcrClient.recognize(image)
                guard !Task.isCancelled, scanGeneration == current else { return }
                if seeds.isEmpty {
                    screenshotScan = .error(
                        title: "No seed found",
                        message: "Use a full-size screenshot that shows the Dungeon Seed in the hero stats window.",
                        preview: image
                    )
                } else if autoAnalyzeSingle, seeds.count == 1 {
                    screenshotScan = nil
                    open(seeds: [seeds[0].code])
                } else {
                    screenshotScan = .found(seeds)
                }
            } catch {
                guard !Task.isCancelled, scanGeneration == current else { return }
                screenshotScan = .error(
                    title: "Could not open that image",
                    message: "Try a PNG or JPEG screenshot."
                )
            }
        }
    }

    func showScreenshotLoadError() {
        scanTask?.cancel()
        scanGeneration += 1
        screenshotScan = .error(
            title: "Could not open that image",
            message: "Try a PNG or JPEG screenshot."
        )
    }

    func analyzeScreenshotSeeds(_ codes: [String]) {
        scanTask?.cancel()
        scanGeneration += 1
        screenshotScan = nil
        open(seeds: codes)
    }

    func dismissScreenshot() {
        scanTask?.cancel()
        scanGeneration += 1
        screenshotScan = nil
    }

    private func appendSession(_ session: AnalyzeSession) {
        sessions.append(session)
        while sessions.count > Self.maxSessions {
            sessions.removeFirst().cancel()
        }
        activeID = session.id
    }
}

enum ScreenshotScan {
    case reading
    case found([RecognizedSeed])
    case error(title: String, message: String, preview: UIImage? = nil)
}
