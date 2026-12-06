// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import Observation
import SeedSeekerKit
import UIKit

/// One Scout Analyze session: request context plus the loaded report.
@MainActor @Observable
final class AnalyzeSession: Identifiable {
    let id = UUID()
    var seedInput: String
    var challenges: [String]
    var lorePages: Bool
    var trinket: String?
    private(set) var report: SeedReportDocument?
    private(set) var error: String?
    private(set) var loading = false
    private var generation = 0

    init(seed: String, challenges: [String] = [], lorePages: Bool = false, trinket: String? = nil) {
        seedInput = SeedCode.formatInput(seed)
        self.challenges = challenges
        self.lorePages = lorePages
        self.trinket = trinket
    }

    var title: String { report?.seed.code ?? seedInput }

    var challengeMask: Int {
        EngineInfo.shared.challengeNames
            .filter { challenges.contains($0.value) }
            .reduce(0) { $0 | $1.key }
    }

    var mapWorld: ScoutWorld? {
        guard let report else { return nil }
        let offers = report.trinkets?.offers.compactMap { ItemCatalog.findById($0.id) } ?? []
        let feelings = Dictionary(uniqueKeysWithValues: report.floors.compactMap { floor -> (Int, FloorFeeling)? in
            guard let feeling = FloorFeeling.fromReport(floor.feeling) else { return nil }
            return (floor.depth, feeling)
        })
        let ringGems = report.ringGems.flatMap(RingGems.init(ordinals:)) ?? .catalogDefault
        return ScoutWorld(
            seed: report.seed.code,
            items: [],
            ringGems: ringGems,
            trinketOrder: offers,
            feelings: feelings,
            selectedTrinket: report.trinkets?.selected
        )
    }

    func editSeed(_ value: String) {
        seedInput = SeedCode.formatInput(value)
        error = nil
    }

    func load() {
        let seed = SeedCode.formatInput(seedInput)
        guard SeedCode.isScoutable(seed) else {
            error = "Choose a daily date or enter a XXX-XXX-XXX seed"
            return
        }
        seedInput = seed
        loading = true
        error = nil
        generation += 1
        let current = generation
        let request = SeedReportRequest(
            seed: seed,
            challenges: challenges,
            lorePages: lorePages,
            trinket: trinket
        )
        Task {
            do {
                let document = try await SeedReportClient.shared.load(request)
                guard generation == current else { return }
                report = document
                if let selected = document.trinkets?.selected {
                    trinket = selected
                } else if trinket == nil {
                    trinket = "none"
                }
            } catch {
                guard generation == current else { return }
                self.error = Self.describe(error)
            }
            if generation == current { loading = false }
        }
    }

    func selectTrinket(_ id: String?) {
        trinket = id ?? "none"
        load()
    }

    func setChallenges(_ names: [String]) {
        challenges = names
        load()
    }

    func setLorePages(_ enabled: Bool) {
        lorePages = enabled
        load()
    }

    private static func describe(_ error: Error) -> String {
        if let localized = error as? LocalizedError, let text = localized.errorDescription {
            return text
        }
        if error is DecodingError {
            return "The seed report response could not be read."
        }
        return "The seed report could not be generated."
    }
}

@MainActor @Observable
final class AnalyzeModel {
    static let maxSessions = 10

    var sessions: [AnalyzeSession] = []
    var activeID: AnalyzeSession.ID?
    var seedDraft = ""
    var screenshotScan: ScreenshotScan?
    private var scanGeneration = 0
    private var scanTask: Task<Void, Never>?

    var active: AnalyzeSession? {
        sessions.first { $0.id == activeID } ?? sessions.last
    }

    func open(seeds: [String], challenges: [String] = [], lorePages: Bool = false, trinket: String? = nil) {
        for seed in seeds {
            let formatted = SeedCode.formatInput(seed)
            if let existing = sessions.first(where: { $0.seedInput == formatted || $0.report?.seed.code == formatted }) {
                activeID = existing.id
                continue
            }
            let session = AnalyzeSession(seed: formatted, challenges: challenges, lorePages: lorePages, trinket: trinket)
            sessions.append(session)
            if sessions.count > Self.maxSessions {
                sessions.removeFirst(sessions.count - Self.maxSessions)
            }
            activeID = session.id
            session.load()
        }
    }

    func openDraft() {
        let seed = SeedCode.formatInput(seedDraft)
        guard !seed.isEmpty else { return }
        open(seeds: [seed])
        seedDraft = ""
    }

    func close(_ id: AnalyzeSession.ID) {
        sessions.removeAll { $0.id == id }
        if activeID == id { activeID = sessions.last?.id }
    }

    func beginScreenshot(_ image: UIImage) {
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
                        message: "Use a full-size screenshot that shows the Dungeon Seed in the hero stats window."
                    )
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
}

enum ScreenshotScan {
    case reading
    case found([RecognizedSeed])
    case error(title: String, message: String)
}
