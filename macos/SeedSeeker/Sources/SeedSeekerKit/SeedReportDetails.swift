// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

extension SeedReportDocument {
    /// Matches the report's tagged `accessibility` object (`docs/seed-report-format.md`).
    public enum Accessibility: Decodable, Sendable, Equatable {
        case independent
        case choice(group: Int, option: Int)
        case scenarios(group: Int, mask: String)

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            switch try container.decode(String.self, forKey: .type) {
            case "independent":
                self = .independent
            case "choice":
                self = .choice(
                    group: try container.decode(Int.self, forKey: .group),
                    option: try container.decode(Int.self, forKey: .option)
                )
            case "scenarios":
                self = .scenarios(
                    group: try container.decode(Int.self, forKey: .group),
                    mask: try container.decode(String.self, forKey: .mask)
                )
            case let other:
                throw DecodingError.dataCorruptedError(
                    forKey: .type, in: container,
                    debugDescription: "Unknown accessibility type \(other)"
                )
            }
        }

        private enum CodingKeys: String, CodingKey {
            case type, group, option, mask
        }
    }

    public struct Ranges: Decodable, Sendable, Equatable {
        public let quantity: Range?
        public let tier: Range?
        public let level: Range?
    }

    public enum Condition: Decodable, Sendable, Equatable {
        case challenge(challenge: String, enabled: Bool)
        case trinket(events: [TrinketEvent])
        case artifact(events: [ArtifactEvent])
        case quest(quest: String, depth: Int?)
        case choice(group: String, optionCount: Int, selectedCount: Int, favorRequirement: Int?)
        case inventory(requirement: String)
        case runtime(state: String)

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            switch try container.decode(String.self, forKey: .type) {
            case "challenge":
                self = .challenge(
                    challenge: try container.decode(String.self, forKey: .challenge),
                    enabled: try container.decode(Bool.self, forKey: .enabled)
                )
            case "trinket":
                self = .trinket(events: try container.decode([TrinketEvent].self, forKey: .events))
            case "artifact":
                self = .artifact(events: try container.decode([ArtifactEvent].self, forKey: .events))
            case "quest":
                self = .quest(
                    quest: try container.decode(String.self, forKey: .quest),
                    depth: try container.decodeIfPresent(Int.self, forKey: .depth)
                )
            case "choice":
                self = .choice(
                    group: try container.decode(String.self, forKey: .group),
                    optionCount: try container.decode(Int.self, forKey: .optionCount),
                    selectedCount: try container.decode(Int.self, forKey: .selectedCount),
                    favorRequirement: try container.decodeIfPresent(Int.self, forKey: .favorRequirement)
                )
            case "inventory":
                self = .inventory(requirement: try container.decode(String.self, forKey: .requirement))
            case "runtime":
                self = .runtime(state: try container.decode(String.self, forKey: .state))
            case let other:
                throw DecodingError.dataCorruptedError(
                    forKey: .type, in: container,
                    debugDescription: "Unknown condition type \(other)"
                )
            }
        }

        private enum CodingKeys: String, CodingKey {
            case type, challenge, enabled, events, quest, depth
            case group, optionCount, selectedCount, favorRequirement
            case requirement, state
        }
    }

    public struct TrinketEvent: Decodable, Sendable, Equatable {
        public let beforeDepth: Int
        public let kind: String
        public let trinket: String?
        public let minUpgrades: Int?
    }

    public struct ArtifactEvent: Decodable, Sendable, Equatable {
        public let beforeDepth: Int
        public let kind: String
        public let artifact: String
    }

    public struct Encounter: Decodable, Sendable, Equatable {
        public let mob: String
        public let quantity: Int
        public let rewards: [EncounterReward]?
    }

    public struct EncounterReward: Decodable, Sendable, Equatable {
        public let item: String?
        public let category: String
        public let level: Int?
        public let cursed: Bool?
        public let effect: String?
        public let prediction: String
        public let chance: Chance?
    }

    public struct Chance: Decodable, Sendable, Equatable {
        public let numerator: Int
        public let denominator: Int
    }

    public enum LevelRule: Decodable, Sendable, Equatable {
        case range(min: Int, max: Int)
        case transferUpgrade(transfer: Int)

        public init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            switch try container.decode(String.self, forKey: .type) {
            case "range":
                self = .range(
                    min: try container.decode(Int.self, forKey: .min),
                    max: try container.decode(Int.self, forKey: .max)
                )
            case "transfer_upgrade":
                self = .transferUpgrade(
                    transfer: try container.decode(Int.self, forKey: .transfer)
                )
            case let other:
                throw DecodingError.dataCorruptedError(
                    forKey: .type, in: container,
                    debugDescription: "Unknown level rule type \(other)"
                )
            }
        }

        private enum CodingKeys: String, CodingKey {
            case type, min, max, transfer
        }
    }

    public struct SlotCandidate: Decodable, Sendable, Equatable, Identifiable {
        public let item: String
        public let drifts: [Int]
        public let weight: Int
        public var id: String { item }
    }
}

extension SeedReportDocument.Item {
    /// Mirrors `transferUpgrade` followed by `visiblyUpgraded`, matching `ScoutItem.displayedUpgrade`.
    public var displayedUpgrade: Int {
        guard upgrade > 0 else { return upgrade }
        let cap: Int
        switch id {
        case "sandals_of_nature": cap = 3
        case "ethereal_chains", "timekeepers_hourglass": cap = 5
        default: return upgrade
        }
        let internalLevel = (upgrade * cap + 5) / 10
        return (internalLevel * 10 + cap / 2) / cap
    }
}

/// Shareable Analyze seed link (`/analyze?seed=...&challenge=...&lore=1&trinket=...`
/// and legacy `/?scout=...`), matching `web-v2/src/features/analyze/seed-link.ts`.
public struct AnalyzeSeedLink: Hashable, Sendable {
    public static let webOrigin = "https://seedseeker.nerdcoder.xyz"

    public let seed: String
    public let challenges: [String]
    public let lorePages: Bool
    public let trinket: String

    public init(seed: String, challenges: [String] = [], lorePages: Bool = false, trinket: String? = nil) {
        self.seed = SeedCode.formatInput(seed)
        self.challenges = Array(Set(challenges)).sorted()
        self.lorePages = lorePages
        if let trinket, !trinket.isEmpty {
            self.trinket = trinket
        } else {
            self.trinket = "none"
        }
    }

    public var webURL: URL? {
        var components = URLComponents(string: "\(Self.webOrigin)/analyze")
        var items = [URLQueryItem(name: "seed", value: seed)]
        for challenge in challenges {
            items.append(URLQueryItem(name: "challenge", value: challenge))
        }
        if lorePages {
            items.append(URLQueryItem(name: "lore", value: "1"))
        }
        if trinket != "none" {
            items.append(URLQueryItem(name: "trinket", value: trinket))
        }
        components?.queryItems = items
        return components?.url
    }

    public static func parse(_ url: URL) -> AnalyzeSeedLink? {
        guard let components = URLComponents(url: url, resolvingAgainstBaseURL: false),
              let items = components.queryItems, !items.isEmpty
        else { return nil }
        if let rawSeed = items.first(where: { $0.name == "seed" })?.value?.trimmingCharacters(in: .whitespacesAndNewlines),
           !rawSeed.isEmpty {
            let formatted = SeedCode.formatInput(rawSeed)
            guard SeedCode.isScoutable(formatted) else { return nil }
            let validNames = Set(EngineInfo.shared.challengeNames.values)
            let selected = items
                .filter { $0.name == "challenge" }
                .compactMap(\.value)
                .filter { validNames.contains($0) }
            let lore = items.first(where: { $0.name == "lore" })?.value == "1"
            let trinket = items.first(where: { $0.name == "trinket" })?.value?.trimmingCharacters(in: .whitespacesAndNewlines)
            return AnalyzeSeedLink(seed: formatted, challenges: selected, lorePages: lore, trinket: trinket)
        }
        if let scout = items.first(where: { $0.name == "scout" })?.value?.trimmingCharacters(in: .whitespacesAndNewlines),
           !scout.isEmpty {
            let formatted = SeedCode.formatInput(scout)
            guard SeedCode.isScoutable(formatted) else { return nil }
            return AnalyzeSeedLink(seed: formatted)
        }
        return nil
    }
}
