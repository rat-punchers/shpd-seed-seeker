// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import XCTest
@testable import SeedSeekerKit

@MainActor
final class ClusterHelperTests: XCTestCase {
    private let invitation = "http://10.0.0.8:46003/join#join=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"

    func testJoiningRequiresConsentAndValidInputs() async {
        let helper = ClusterHelper(name: "Mac", availableWorkers: 2048) { _ in
            XCTFail("No command expected")
            return Data()
        }
        XCTAssertEqual(helper.capacity, 1)
        XCTAssertEqual(helper.maxWorkers, 1024)
        XCTAssertEqual(ClusterHelper(name: "Server", availableWorkers: 64) { _ in Data() }.maxWorkers, 64)
        XCTAssertFalse(helper.canJoin)
        helper.paste(invitation)
        XCTAssertEqual(helper.host, "http://10.0.0.8:46003")
        XCTAssertTrue(helper.canJoin)

        helper.name = " \n "
        XCTAssertFalse(helper.canJoin)
        helper.join()
        helper.name = " " + String(repeating: "🌱", count: 20) + "\n"
        XCTAssertTrue(helper.canJoin)
        helper.name = String(repeating: "🌱", count: 20) + "x"
        XCTAssertFalse(helper.canJoin)
        helper.name = "Desk\nMac"
        XCTAssertFalse(helper.canJoin)
        helper.name = "Mac"
        helper.capacity = 1025
        XCTAssertFalse(helper.canJoin)
        helper.capacity = 0
        XCTAssertFalse(helper.canJoin)
        helper.capacity = 1
        helper.paste("http://10.0.0.8:46003/#host=example")
        XCTAssertNil(helper.host)
        XCTAssertNotNil(helper.error)
        XCTAssertFalse(helper.canJoin)
        helper.paste(invitation)
        helper.stop()
        XCTAssertFalse(helper.canJoin)
        XCTAssertNil(helper.host)
        helper.join()
    }

    func testControllerUpdatesAndSynchronousStop() async throws {
        var requests: [[String: Any]] = []
        var response = snapshot("connecting")
        let helper = ClusterHelper(name: "  Desk\n", availableWorkers: 4) { data in
            requests.append(try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any]))
            return response
        }
        XCTAssertEqual(helper.maxWorkers, 4)
        helper.capacity = 3
        helper.paste(" \n\(invitation) ")
        helper.join()
        XCTAssertEqual(helper.status?.state, .connecting)
        XCTAssertFalse(helper.canJoin)
        helper.join()
        XCTAssertEqual(requests.count, 1)
        let join = try XCTUnwrap(requests.first)
        XCTAssertEqual(join["type"] as? String, "join")
        XCTAssertEqual(join["link"] as? String, invitation)
        XCTAssertEqual(join["name"] as? String, "Desk")
        XCTAssertEqual(join["capacity"] as? Int, 3)

        for state in ["ready", "disabled", "reconnecting", "searching"] {
            response = snapshot(state)
            helper.poll()
            XCTAssertEqual(helper.status?.state.rawValue, state)
            XCTAssertFalse(helper.canJoin)
            XCTAssertEqual(requests.last as? [String: String], ["type": "status"])
        }
        let status = try XCTUnwrap(helper.status)
        XCTAssertEqual(status.name, "Renamed")
        XCTAssertEqual(status.active, 1)
        XCTAssertEqual(status.workers, 2)
        XCTAssertEqual(status.capacity, 3)
        XCTAssertEqual(status.tested, UInt64.max)
        XCTAssertEqual(status.matches, 123)
        XCTAssertEqual(status.rate, 250.5)

        response = snapshot("idle")
        helper.stop()
        helper.poll()
        helper.stop()
        XCTAssertEqual(requests.count, 6)
        XCTAssertEqual(requests.last as? [String: String], ["type": "leave"])
        helper.shutdown()
        XCTAssertEqual(requests.last as? [String: String], ["type": "shutdown"])
        XCTAssertNil(helper.status)
        XCTAssertNil(helper.host)
        XCTAssertFalse(helper.canJoin)
    }

    func testTerminalErrorRequiresFreshInvitation() async {
        var response = snapshot("connecting")
        let helper = ClusterHelper(name: "iPad", availableWorkers: 1) { _ in response }
        helper.paste(invitation)
        helper.join()
        response = snapshot("error", error: "This link has expired.")
        helper.poll()
        XCTAssertNil(helper.status)
        XCTAssertEqual(helper.error, "This link has expired.")
        XCTAssertFalse(helper.canJoin)
        helper.paste("https://desk.local/join#join=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        XCTAssertEqual(helper.host, "https://desk.local")
        XCTAssertNil(helper.error)
        XCTAssertTrue(helper.canJoin)
    }

    func testUnreadableResponseStopsPotentiallyActiveHelper() async {
        var calls: [String] = []
        let helper = ClusterHelper(name: "Mac", availableWorkers: 1) { data in
            let request = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
            calls.append(try XCTUnwrap(request["type"] as? String))
            return Data()
        }
        helper.paste(invitation)
        helper.join()
        XCTAssertEqual(calls, ["join", "leave"])
        XCTAssertNil(helper.status)
        XCTAssertNotNil(helper.error)
        XCTAssertFalse(helper.canJoin)
    }

    func testCanRetryStoppingIfLeaveFailsWhileReconnecting() async {
        var response: Data? = snapshot("reconnecting")
        let helper = ClusterHelper(name: "Mac", availableWorkers: 4) { _ in
            guard let response else { throw CocoaError(.coderInvalidValue) }
            return response
        }
        helper.paste(invitation)
        helper.join()
        response = nil
        helper.stop()
        XCTAssertEqual(helper.status?.state, .reconnecting)
        XCTAssertNotNil(helper.error)
        XCTAssertFalse(helper.canJoin)
        response = snapshot("idle")
        helper.stop()
        XCTAssertNil(helper.status)
        XCTAssertNil(helper.error)
    }

    private func snapshot(_ state: String, error: String? = nil) -> Data {
        Data("""
        {"state":"\(state)","name":"Renamed","active":1,"workers":2,"capacity":3,
         "tested":18446744073709551615,"matches":123,"rate":250.5,"error":\(error.map { "\"\($0)\"" } ?? "null")}
        """.utf8)
    }
}
