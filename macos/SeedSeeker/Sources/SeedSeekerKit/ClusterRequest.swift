// SPDX-License-Identifier: GPL-3.0-or-later
import CSeedFinder
import Foundation

struct ClusterRequest: Encodable {
    let type: String
    var address: String?
    var origin: String?
    var link: String?
    var host: String?
    var port: UInt16?
    var id: String?
    var name: String?
    var capacity: Int?
    var workers: Int?
    var enabled: Bool?
    var schedule: VolunteerSchedule?

    static func engineCommand(_ request: Data) throws -> Data {
        try enginePacket { out, length in
            request.withUnsafeBytes { bytes in
                seedfinder_cluster(bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count, out, length)
            }
        }
    }
}
