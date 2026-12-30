// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

/// One active, opt-in public search advertised by the community lobby.
public struct PublicSearchListing: Codable, Identifiable, Equatable, Sendable {
    public let room: String
    public let joinToken: String
    public let title: String
    public let helpers: Int
    public let searching: Bool
    public let updatedAt: Int64

    public var id: String { room }

    public init(
        room: String,
        joinToken: String,
        title: String,
        helpers: Int,
        searching: Bool,
        updatedAt: Int64
    ) {
        self.room = room
        self.joinToken = joinToken
        self.title = title
        self.helpers = helpers
        self.searching = searching
        self.updatedAt = updatedAt
    }
}

public enum CommunityLobbyError: LocalizedError, Equatable, Sendable {
    case invalidOrigin
    case unavailable(statusCode: Int)
    case responseTooLarge

    public var errorDescription: String? {
        switch self {
        case .invalidOrigin:
            "The community lobby address is not valid."
        case .unavailable:
            "Public lobby is unavailable right now. Try again shortly."
        case .responseTooLarge:
            "Public lobby response exceeded the allowed size limit."
        }
    }
}

private final class LobbyNoRedirectDelegate: NSObject, URLSessionTaskDelegate, Sendable {
    func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest,
        completionHandler: @escaping (URLRequest?) -> Void
    ) {
        completionHandler(nil)
    }
}

/// Client for the public community search lobby (`/cluster/lobby`).
public enum CommunityLobby {
    public static let defaultOrigin = "https://seedseeker.nerdcoder.xyz"
    public static let originEnvironmentKey = "SEED_SEEKER_CLOUD_ORIGIN"
    public static let lobbyPath = "/cluster/lobby"
    public static let maxResponseBytes = 512 * 1024

    private static let noRedirectDelegate = LobbyNoRedirectDelegate()
    private static let defaultSession: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.httpShouldSetCookies = false
        config.urlCache = nil
        return URLSession(configuration: config, delegate: noRedirectDelegate, delegateQueue: nil)
    }()

    private struct LobbyResponse: Decodable {
        let searches: [PublicSearchListing]?
    }

    /// Resolves the lobby origin from `SEED_SEEKER_CLOUD_ORIGIN` if set and valid,
    /// otherwise falls back to `defaultOrigin`.
    public static func resolvedOrigin(
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> String {
        guard let raw = environment[originEnvironmentKey] else { return defaultOrigin }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              let sanitized = ClusterLink.sanitizedOrigin(trimmed)
        else { return defaultOrigin }
        return sanitized
    }

    /// Constructs the `/join?room=...#join=...` link for a public search listing.
    public static func joinLink(origin: String = resolvedOrigin(), listing: PublicSearchListing) -> String {
        let base = normalizedOrigin(origin)
        return "\(base)/join?room=\(listing.room)#join=\(listing.joinToken)"
    }

    /// Decodes a `/cluster/lobby` response, drops malformed entries, deduplicates
    /// by room ID, and sorts actively searching rooms with fewest helpers first.
    public static func parseResponse(_ data: Data) throws -> [PublicSearchListing] {
        let payload = try JSONDecoder().decode(LobbyResponse.self, from: data)
        guard let raw = payload.searches else { return [] }

        var byRoom: [String: PublicSearchListing] = [:]
        for entry in raw {
            let cleanTitle = entry.title.trimmingCharacters(in: .whitespacesAndNewlines)
            guard ClusterLink.validRoom(entry.room),
                  ClusterLink.validToken(entry.joinToken),
                  validTitle(cleanTitle),
                  entry.helpers >= 0
            else { continue }
            let normalized = PublicSearchListing(
                room: entry.room,
                joinToken: entry.joinToken,
                title: cleanTitle,
                helpers: entry.helpers,
                searching: entry.searching,
                updatedAt: entry.updatedAt
            )
            if let existing = byRoom[entry.room], existing.updatedAt > normalized.updatedAt {
                continue
            }
            byRoom[entry.room] = normalized
        }

        return byRoom.values.sorted { lhs, rhs in
            if lhs.searching != rhs.searching { return lhs.searching }
            if lhs.helpers != rhs.helpers { return lhs.helpers < rhs.helpers }
            if lhs.updatedAt != rhs.updatedAt { return lhs.updatedAt > rhs.updatedAt }
            return lhs.room < rhs.room
        }
    }

    /// Fetches the current list of active public searches from the lobby endpoint.
    public static func fetch(
        origin: String = resolvedOrigin(),
        session: URLSession? = nil
    ) async throws -> [PublicSearchListing] {
        let base = normalizedOrigin(origin)
        guard ClusterLink.sanitizedOrigin(base) != nil,
              let url = URL(string: "\(base)\(lobbyPath)")
        else { throw CommunityLobbyError.invalidOrigin }

        var request = URLRequest(url: url)
        request.cachePolicy = .reloadIgnoringLocalCacheData
        request.timeoutInterval = 15

        let activeSession = session ?? defaultSession
        let (bytes, response) = try await activeSession.bytes(for: request, delegate: noRedirectDelegate)
        if let http = response as? HTTPURLResponse, http.statusCode != 200 {
            throw CommunityLobbyError.unavailable(statusCode: http.statusCode)
        }
        if response.expectedContentLength > Int64(maxResponseBytes) {
            throw CommunityLobbyError.responseTooLarge
        }

        var data = Data()
        if response.expectedContentLength > 0 {
            data.reserveCapacity(min(Int(response.expectedContentLength), maxResponseBytes))
        }
        for try await byte in bytes {
            if data.count >= maxResponseBytes {
                throw CommunityLobbyError.responseTooLarge
            }
            data.append(byte)
        }
        return try parseResponse(data)
    }

    private static func normalizedOrigin(_ origin: String) -> String {
        var text = origin.trimmingCharacters(in: .whitespacesAndNewlines)
        while text.hasSuffix("/") { text.removeLast() }
        return text
    }

    private static func validTitle(_ title: String) -> Bool {
        (1...80).contains(title.utf16.count)
            && !title.unicodeScalars.contains(where: { $0.properties.generalCategory == .control })
    }
}
