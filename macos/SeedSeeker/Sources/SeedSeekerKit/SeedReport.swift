import CSeedFinder
import Foundation

/// Analyze request matching `docs/seed-report-format.md`.
public struct SeedReportRequest: Hashable, Sendable {
    public var seed: String
    public var challenges: [String]
    public var lorePages: Bool
    /// Offer id, `"none"`, or nil to resolve from `query`.
    public var trinket: String?
    public var queryJSON: Data?

    public init(
        seed: String,
        challenges: [String] = [],
        lorePages: Bool = false,
        trinket: String? = nil,
        queryJSON: Data? = nil
    ) {
        self.seed = seed
        self.challenges = challenges
        self.lorePages = lorePages
        self.trinket = trinket
        self.queryJSON = queryJSON
    }

    public func encoded() throws -> Data {
        var object: [String: Any] = ["seed": seed]
        if !challenges.isEmpty { object["challenges"] = challenges }
        if lorePages { object["lorePages"] = true }
        if let trinket { object["trinket"] = trinket }
        if let queryJSON,
           let query = try JSONSerialization.jsonObject(with: queryJSON) as? [String: Any] {
            object["query"] = query
        }
        return try JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
    }
}

/// Loads Analyze reports through `seedfinder_seed_report`.
public actor SeedReportClient {
    public static let shared = SeedReportClient()

    public func load(_ request: SeedReportRequest) throws -> SeedReportDocument {
        let input = try request.encoded()
        let packet = try enginePacket { out, length in
            input.withUnsafeBytes { bytes in
                seedfinder_seed_report(
                    bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count, out, length)
            }
        }
        return try JSONDecoder().decode(SeedReportDocument.self, from: packet)
    }
}

public struct SeedReportDocument: Decodable, Sendable {
    public let format: String
    public let schemaVersion: Int
    public let shpdVersion: String
    public let shpdCommit: String
    public let status: String
    public let notes: [String]
    public let sections: [String]
    public let seed: Seed
    public let query: QueryMatch?
    public let identities: Identities?
    public let ringGems: [Int]?
    public let trinkets: Trinkets?
    public let floors: [Floor]
    public let quests: [Quest]?

    public func hasSection(_ name: String) -> Bool { sections.contains(name) }

    public struct Seed: Decodable, Sendable {
        public let code: String
        public let value: Int64
        public let daily: Bool
    }

    public struct QueryMatch: Decodable, Sendable {
        public let matchedRequirements: Int
        public let totalRequirements: Int
    }

    public struct Identities: Decodable, Sendable {
        public let scrolls: [Identity]
        public let potions: [Identity]
        public let rings: [Identity]
    }

    public struct Identity: Decodable, Sendable, Identifiable {
        public let name: String
        public let appearance: String
        public let description: String?
        public let spriteIndex: Int
        public let icon: [Int]?
        public var id: String { name }
    }

    public struct ItemRef: Decodable, Sendable, Identifiable {
        public let id: String
        public let name: String
        public let description: String?
        public let spriteIndex: Int
        public let matched: Bool
    }

    public struct Trinkets: Decodable, Sendable {
        public let offers: [ItemRef]
        public let selected: String?
        public let transmutationOrder: [ItemRef]
        public let artifactDecks: [ArtifactDeck]?
        public let timing: Timing?
    }

    public struct ArtifactDeck: Decodable, Sendable {
        public let depth: Int
        public let order: [ItemRef]
    }

    public struct Timing: Decodable, Sendable {
        public let catalystDepth: Int
        public let firstAlchemyPotDepth: Int
        public let firstAlchemyPotSecret: Bool
        public let selectionDepth: Int
        public let firstEffectiveDepth: Int
        public let optionEffects: [String]
    }

    public struct Floor: Decodable, Sendable, Identifiable {
        public let depth: Int
        public let feeling: String?
        public let rooms: [String]?
        public let builder: String?
        public let appearances: [Appearance]?
        public let items: [Item]
        public let branches: [Branch]
        public var id: Int { depth }
    }

    public struct Appearance: Decodable, Sendable {
        public let kind: String
        public let room: String?
        public let secret: Bool
    }

    public struct Branch: Decodable, Sendable, Identifiable {
        public let branch: Int
        public let kind: String
        public let objective: String
        public let access: BranchAccess
        public var id: Int { branch }
    }

    public struct BranchAccess: Decodable, Sendable {
        public let quest: String
        public let requiresAcceptance: Bool
        public let requiredItem: String?
    }

    public struct Item: Decodable, Sendable, Identifiable {
        public let id: String
        public let name: String
        public let category: String
        public let description: String?
        public let spriteIndex: Int
        public let icon: [Int]?
        public let upgrade: Int
        public let effect: Effect?
        public let cursed: Bool
        public let secret: Bool
        public let depth: Int
        public let source: String
        public let accessibility: Accessibility
        public let matched: Bool
        public let resinDonor: Bool
        public let excluded: Bool
        public let prediction: String?
        /// Stable list identity; item `id` alone repeats across floors/sources.
        public var listID: String { "\(depth)-\(id)-\(source)-\(upgrade)-\(spriteIndex)" }
    }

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

    public struct Effect: Decodable, Sendable {
        public let name: String
        public let kind: String
    }

    public struct Quest: Decodable, Sendable, Identifiable {
        public let quest: String
        public let variant: String
        public let depth: Int
        public let spawnDepthRange: Range
        public let rewards: Rewards
        public let slots: [RewardSlot]?
        public let upgradesPinned: Bool?
        public let totalUpgradeValue: Int?
        public var id: String { "\(quest)-\(depth)" }
    }

    public struct Range: Decodable, Sendable {
        public let min: Int
        public let max: Int
    }

    public struct Rewards: Decodable, Sendable {
        public let source: String
        public let optionCount: Int
        public let selectedCount: Int
        public let favorRequirement: Int?
    }

    public struct RewardSlot: Decodable, Sendable, Identifiable {
        public let slot: Int
        public let item: String
        public let level: Int
        public let levelPinned: Bool
        public let role: String?
        public let effect: String?
        public let scenarioCount: Int
        public var id: Int { slot }
    }
}
