// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import os
import XCTest
@testable import SeedSeekerKit

private final class HelperCommandBox: @unchecked Sendable {
    private let lock = NSLock()
    private var _requests: [[String: Any]] = []
    private var _response: Data?
    private var _discoverResponse: Data?
    private var _discoverGate: DispatchSemaphore?
    private var _discoverOnMainThread: Bool?

    var requests: [[String: Any]] { lock.withLock { _requests } }
    var calls: [String] { lock.withLock { _requests.compactMap { $0["type"] as? String } } }
    var response: Data? {
        get { lock.withLock { _response } }
        set { lock.withLock { _response = newValue } }
    }
    var discoverResponse: Data? {
        get { lock.withLock { _discoverResponse } }
        set { lock.withLock { _discoverResponse = newValue } }
    }
    var discoverGate: DispatchSemaphore? {
        get { lock.withLock { _discoverGate } }
        set { lock.withLock { _discoverGate = newValue } }
    }
    var discoverOnMainThread: Bool? { lock.withLock { _discoverOnMainThread } }

    func send(_ data: Data) throws -> Data {
        guard let request = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw CocoaError(.coderInvalidValue)
        }
        let type = request["type"] as? String
        let gate: DispatchSemaphore? = lock.withLock {
            _requests.append(request)
            if type == "discover" {
                _discoverOnMainThread = Thread.isMainThread
                return _discoverGate
            }
            return nil
        }
        gate?.wait()
        let reply: Data? = lock.withLock {
            type == "discover" ? _discoverResponse : _response
        }
        guard let reply else { throw CocoaError(.coderInvalidValue) }
        return reply
    }
}

@MainActor
final class ClusterHelperTests: XCTestCase {
    private let address = "10.0.0.8:46003"

    func testJoiningRequiresAddressAndValidInputs() async {
        let helper = ClusterHelper(name: "Mac", availableWorkers: 2048) { _ in
            XCTFail("No command expected")
            return Data()
        }
        XCTAssertEqual(helper.capacity, 1)
        XCTAssertEqual(helper.maxWorkers, 1024)
        XCTAssertEqual(ClusterHelper(name: "Server", availableWorkers: 64) { _ in Data() }.maxWorkers, 64)
        XCTAssertFalse(helper.canJoin)
        XCTAssertTrue(helper.canQuickJoin)

        helper.address = " \(address) \n"
        XCTAssertTrue(helper.canJoin)
        XCTAssertTrue(helper.canQuickJoin)

        helper.name = " \n "
        XCTAssertFalse(helper.canJoin)
        XCTAssertFalse(helper.canQuickJoin)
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
        XCTAssertFalse(helper.canQuickJoin)
        helper.capacity = 0
        XCTAssertFalse(helper.canJoin)
        helper.capacity = 1
        helper.address = "   "
        XCTAssertFalse(helper.canJoin)
        XCTAssertTrue(helper.canQuickJoin)
        helper.join()

        helper.address = address
        helper.isBlocked = { true }
        XCTAssertFalse(helper.canJoin)
        XCTAssertFalse(helper.canQuickJoin)
        helper.join()
    }

    func testControllerUpdatesAndSynchronousStop() async throws {
        let box = HelperCommandBox()
        box.response = snapshot("connecting")
        let helper = ClusterHelper(name: "  Desk\n", availableWorkers: 4, command: box.send)
        XCTAssertEqual(helper.maxWorkers, 4)
        helper.capacity = 3
        helper.address = " \n\(address) "
        helper.join()
        XCTAssertEqual(helper.status?.state, .connecting)
        XCTAssertEqual(helper.host, address)
        XCTAssertFalse(helper.canJoin)
        XCTAssertFalse(helper.canQuickJoin)
        helper.join()
        XCTAssertEqual(box.requests.count, 1)
        let join = try XCTUnwrap(box.requests.first)
        XCTAssertEqual(join["type"] as? String, "join")
        XCTAssertEqual(join["address"] as? String, address)
        XCTAssertNil(join["link"])
        XCTAssertEqual(join["name"] as? String, "Desk")
        XCTAssertEqual(join["capacity"] as? Int, 3)

        for state in ["ready", "disabled", "reconnecting", "searching"] {
            box.response = snapshot(state)
            helper.poll()
            XCTAssertEqual(helper.status?.state.rawValue, state)
            XCTAssertFalse(helper.canJoin)
            XCTAssertEqual(box.requests.last as? [String: String], ["type": "status"])
        }
        let status = try XCTUnwrap(helper.status)
        XCTAssertEqual(status.name, "Renamed")
        XCTAssertEqual(status.active, 1)
        XCTAssertEqual(status.workers, 2)
        XCTAssertEqual(status.capacity, 3)
        XCTAssertEqual(status.tested, UInt64.max)
        XCTAssertEqual(status.matches, 123)
        XCTAssertEqual(status.rate, 250.5)

        box.response = snapshot("idle")
        helper.stop()
        helper.poll()
        helper.stop()
        XCTAssertEqual(box.requests.count, 6)
        XCTAssertEqual(box.requests.last as? [String: String], ["type": "leave"])
        helper.shutdown()
        XCTAssertEqual(box.requests.last as? [String: String], ["type": "shutdown"])
        XCTAssertNil(helper.status)
        XCTAssertNil(helper.host)
        XCTAssertTrue(helper.canJoin)
    }

    func testDiscoverRunsOffMainActorAndQuickJoinConnectsDirectly() async throws {
        let box = HelperCommandBox()
        box.discoverResponse = Data("""
        {"hosts":[
          {"name":"Desk","origin":"http://192.168.1.20:46003","source":"lan","peers":2,"compatible":true},
          {"name":"Old Mac","origin":"http://100.64.0.5:46003","source":"tailnet","peers":0,"compatible":false}
        ]}
        """.utf8)
        box.response = snapshot("connecting")

        let helper = ClusterHelper(name: "iPad", availableWorkers: 4, command: box.send)
        await helper.discover()
        XCTAssertEqual(box.discoverOnMainThread, false)
        XCTAssertFalse(helper.discovering)
        XCTAssertEqual(helper.discovered.count, 2)
        XCTAssertEqual(helper.discovered[0].id, "http://192.168.1.20:46003")
        XCTAssertEqual(helper.discovered[0].sourceLabel, "LAN")
        XCTAssertEqual(helper.discovered[1].sourceLabel, "Tailnet")
        XCTAssertFalse(helper.discovered[1].compatible)

        // Manual address is empty, yet quick-joining a discovered host works.
        XCTAssertFalse(helper.canJoin)
        XCTAssertTrue(helper.canQuickJoin)
        helper.join(address: helper.discovered[0].origin)
        XCTAssertEqual(helper.host, "http://192.168.1.20:46003")
        XCTAssertEqual(helper.status?.state, .connecting)
        let join = try XCTUnwrap(box.requests.last)
        XCTAssertEqual(join["type"] as? String, "join")
        XCTAssertEqual(join["address"] as? String, "http://192.168.1.20:46003")
    }

    func testStopCancelsInFlightDiscovery() async throws {
        let box = HelperCommandBox()
        let gate = DispatchSemaphore(value: 0)
        box.discoverGate = gate
        box.discoverResponse = Data("""
        {"hosts":[{"name":"Desk","origin":"http://192.168.1.20:46003","source":"lan","peers":0,"compatible":true}]}
        """.utf8)

        let helper = ClusterHelper(name: "Mac", availableWorkers: 2, command: box.send)
        helper.refreshDiscovery()
        XCTAssertTrue(helper.discovering)
        helper.stop()
        XCTAssertFalse(helper.discovering)
        gate.signal()
        try await Task.sleep(for: .milliseconds(50))
        XCTAssertTrue(helper.discovered.isEmpty)
        XCTAssertFalse(helper.discovering)
    }

    func testTerminalErrorAllowsImmediateReconnect() async {
        let box = HelperCommandBox()
        box.response = snapshot("connecting")
        let helper = ClusterHelper(name: "iPad", availableWorkers: 1, command: box.send)
        helper.address = address
        helper.join()
        box.response = snapshot("error", error: "Host stopped.")
        helper.poll()
        XCTAssertNil(helper.status)
        XCTAssertNil(helper.host)
        XCTAssertEqual(helper.error, "Host stopped.")
        XCTAssertTrue(helper.canJoin)

        box.response = snapshot("idle")
        helper.join()
        XCTAssertNil(helper.status)
        XCTAssertEqual(helper.error, "Disconnected from the controller.")
    }

    func testUnreadableResponseStopsPotentiallyActiveHelper() async {
        let box = HelperCommandBox()
        box.response = Data()
        let helper = ClusterHelper(name: "Mac", availableWorkers: 1, command: box.send)
        helper.address = address
        helper.join()
        XCTAssertEqual(box.calls, ["join", "leave"])
        XCTAssertNil(helper.status)
        XCTAssertNotNil(helper.error)
        XCTAssertTrue(helper.canJoin)
    }

    func testCanRetryStoppingIfLeaveFailsWhileReconnecting() async {
        let box = HelperCommandBox()
        box.response = snapshot("reconnecting")
        let helper = ClusterHelper(name: "Mac", availableWorkers: 4, command: box.send)
        helper.address = address
        helper.join()
        box.response = nil
        helper.stop()
        XCTAssertEqual(helper.status?.state, .reconnecting)
        XCTAssertNotNil(helper.error)
        XCTAssertFalse(helper.canJoin)
        box.response = snapshot("idle")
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
