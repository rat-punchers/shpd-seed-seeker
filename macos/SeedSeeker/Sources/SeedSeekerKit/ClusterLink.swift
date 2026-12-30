// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

/// Only the origin is displayed. Never put either credential in a text field,
/// undo history, restoration state or an error message.
struct ClusterLink {
    enum Kind: String {
        case host, join
    }

    let origin: String
    let value: String

    init?(_ text: String, kind: Kind) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.utf8.count <= 4096,
              let url = URLComponents(string: trimmed, encodingInvalidCharacters: false),
              let origin = Self.origin(of: url),
              url.percentEncodedPath == (kind == .host ? "/" : "/join"),
              let fragment = url.percentEncodedFragment, fragment.hasPrefix(kind.rawValue + "=")
        else { return nil }
        let token = fragment.dropFirst(kind.rawValue.count + 1)
        guard token.utf8.count == 32,
              token.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") })
        else { return nil }
        self.origin = origin
        value = trimmed
    }

    static func sanitizedOrigin(_ text: String?) -> String? {
        guard let text, let url = URLComponents(string: text, encodingInvalidCharacters: false),
              url.fragment == nil, url.path.isEmpty || url.path == "/" else { return nil }
        return origin(of: url)
    }

    private static func origin(of url: URLComponents) -> String? {
        guard let scheme = url.scheme?.lowercased(), ["http", "https"].contains(scheme),
              url.user == nil, url.password == nil, url.query == nil,
              let host = url.percentEncodedHost, !host.isEmpty, !host.contains("%"),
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
