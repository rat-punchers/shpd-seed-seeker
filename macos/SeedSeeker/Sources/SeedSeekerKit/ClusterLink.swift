// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

/// Only the origin is displayed. Never put either credential in a text field,
/// undo history, restoration state or an error message.
struct ClusterLink: CustomStringConvertible, CustomDebugStringConvertible {
    enum Kind: String {
        case host, join
    }

    let origin: String
    let value: String
    var description: String { origin }
    var debugDescription: String { "ClusterLink(\(origin))" }

    private init(origin: String, value: String) {
        self.origin = origin
        self.value = value
    }

    /// Accepts tokenized cloud/join links (`https://…/join?room=<id>#join=<token>`)
    /// and open LAN/tailnet targets (`192.168.1.20`, `192.168.1.20:46003`,
    /// `http://192.168.1.20:46003[/join]`, `https://host.ts.net/join`).
    static func parseJoin(_ text: String) -> ClusterLink? {
        if let tokenized = ClusterLink(text, kind: .join) { return tokenized }
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, trimmed.utf8.count <= 4096 else { return nil }
        let candidate: String
        let bareAddress: Bool
        if trimmed.contains("://") {
            candidate = trimmed
            bareAddress = false
        } else if isLocalHttpIPv4(trimmed) {
            candidate = "http://\(trimmed):46003"
            bareAddress = true
        } else {
            candidate = "http://\(trimmed)"
            bareAddress = true
        }
        guard let url = URLComponents(string: candidate, encodingInvalidCharacters: false),
              url.percentEncodedQuery == nil,
              url.percentEncodedFragment == nil,
              let origin = Self.origin(of: url, allowRoomQuery: false)
        else { return nil }
        let path = url.percentEncodedPath
        let isLocalHttp = origin.hasPrefix("http://")
        let validPath = isLocalHttp
            ? (path.isEmpty || path == "/" || path == "/join")
            : (!bareAddress && path == "/join")
        guard validPath else { return nil }
        return ClusterLink(origin: origin, value: bareAddress ? origin : trimmed)
    }

    /// Safe host display label that never exposes `#join=` or `?room=` credentials.
    static func displayHost(for target: String) -> String {
        let trimmed = target.trimmingCharacters(in: .whitespacesAndNewlines)
        if let link = ClusterLink(trimmed, kind: .join) { return link.origin }
        if let idx = trimmed.firstIndex(where: { $0 == "?" || $0 == "#" }) {
            let prefix = String(trimmed[..<idx])
            return sanitizedOrigin(prefix) ?? prefix
        }
        return trimmed
    }

    init?(_ text: String, kind: Kind = .host) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.utf8.count <= 4096,
              let url = URLComponents(string: trimmed, encodingInvalidCharacters: false),
              let origin = Self.origin(of: url, allowRoomQuery: true),
              url.percentEncodedPath == (kind == .host ? "/" : "/join"),
              let fragment = url.percentEncodedFragment, fragment.hasPrefix(kind.rawValue + "=")
        else { return nil }
        let token = String(fragment.dropFirst(kind.rawValue.count + 1))
        guard Self.validToken(token) else { return nil }
        self.origin = origin
        value = trimmed
    }

    static func validToken(_ token: String) -> Bool {
        token.utf8.count == 32 && token.allSatisfy(isTokenChar)
    }

    static func validRoom(_ room: String) -> Bool {
        room.utf8.count == 24 && room.allSatisfy(isTokenChar)
    }

    private static func isTokenChar(_ ch: Character) -> Bool {
        ch.isASCII && (ch.isLetter || ch.isNumber || ch == "-" || ch == "_")
    }

    private static func isLocalHttpIPv4(_ host: String) -> Bool {
        let parts = host.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 4 else { return false }
        var octets: [Int] = []
        octets.reserveCapacity(4)
        for part in parts {
            guard !part.isEmpty, part.count <= 3,
                  !(part.count > 1 && part.first == "0"),
                  part.allSatisfy({ $0 >= "0" && $0 <= "9" }),
                  let value = Int(part), (0...255).contains(value)
            else { return false }
            octets.append(value)
        }
        let (o0, o1) = (octets[0], octets[1])
        return o0 == 127 || o0 == 10
            || (o0 == 172 && (16...31).contains(o1))
            || (o0 == 192 && o1 == 168)
            || (o0 == 100 && (64...127).contains(o1))
    }

    private static func validQuery(_ query: String?) -> Bool {
        guard let query else { return true }
        guard query.hasPrefix("room=") else { return false }
        return validRoom(String(query.dropFirst(5)))
    }

    static func sanitizedOrigin(_ text: String?) -> String? {
        guard let text, let url = URLComponents(string: text, encodingInvalidCharacters: false),
              url.fragment == nil, url.path.isEmpty || url.path == "/" else { return nil }
        return origin(of: url, allowRoomQuery: false)
    }

    private static func origin(of url: URLComponents, allowRoomQuery: Bool) -> String? {
        let queryOK = allowRoomQuery ? validQuery(url.percentEncodedQuery) : url.percentEncodedQuery == nil
        guard let scheme = url.scheme?.lowercased(), ["http", "https"].contains(scheme),
              url.user == nil, url.password == nil, queryOK,
              let host = url.percentEncodedHost, !host.isEmpty, !host.contains("%"),
              scheme == "https" || isLocalHttpIPv4(host),
              url.port.map({ (1...65535).contains($0) }) ?? true else { return nil }
        return "\(scheme)://\(host)" + (url.port.map { ":\($0)" } ?? "")
    }
}

enum ClusterDeviceName {
    static func validated(_ text: String) -> String? {
        let name = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (1...40).contains(name.utf16.count),
              !name.unicodeScalars.contains(where: { $0.properties.generalCategory == .control })
        else { return nil }
        return name
    }
}
