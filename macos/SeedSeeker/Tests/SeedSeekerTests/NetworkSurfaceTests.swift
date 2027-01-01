// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import XCTest
@testable import SeedSeekerKit
@testable import SeedSeeker

@MainActor
final class NetworkSurfaceTests: XCTestCase {
    // No live discoveries, lobby requests, pasteboard access or controller connections.
    private static let devices: @Sendable (Data) throws -> Data = { request in
        let type = (try JSONSerialization.jsonObject(with: request) as? [String: String])?["type"]
        if type == "discover" {
            return Data("""
            {"hosts":[{"name":"Library Mac","origin":"http://192.168.1.24:46003","source":"lan","peers":2,"compatible":true},
            {"name":"Workshop","origin":"http://100.64.0.8:46003","source":"tailnet","peers":0,"compatible":true}]}
            """.utf8)
        }
        if type == "controller" {
            return Data("""
            {"state":"idle","local":true,"searching":false,"waiting":false,"tested":0,"matches":0,
             "localTested":0,"localMatches":0,"rate":0,"localRate":0,"peers":[]}
            """.utf8)
        }
        return Data("""
        {"state":"searching","name":"Studio Mac","active":3,"capacity":4,"workers":4,"tested":92328,"matches":14,"rate":1453.2}
        """.utf8)
    }

    private static let controller: @Sendable (Data) throws -> Data = { _ in
        Data("""
        {"state":"online","hosting":true,"origin":"http://192.168.1.24:46003","local":true,"searching":true,
         "waiting":false,"tested":381743,"matches":23,"rate":8341.4,"localTested":225112,"localMatches":17,"localRate":5180,
         "peers":[{"id":"1","kind":"native","name":"Workshop","workers":4,"capacity":8,"enabled":true,"online":true,
          "active":4,"tested":127062,"matches":5,"rate":2492.4},
          {"id":"2","kind":"headless","name":"Scout","workers":2,"capacity":4,"enabled":true,"online":true,
          "active":2,"tested":29569,"matches":1,"rate":669}]}
        """.utf8)
    }

    private let size = EnvironmentsView.initialSize
    private let communitySize = ContentView.initialSize

    private static let listings = ["Ring of Wealth +2 in the sewers", "Early wand of lightning", "Prison garden",
                                   "Blacksmith and plate armor", "Huntress • first five floors"].enumerated().map { index, title in
        PublicSearchListing(room: String(repeating: String(index), count: 24), joinToken: String(repeating: "a", count: 32),
                            title: title, helpers: index, searching: index < 3, updatedAt: 0)
    }

    func testInvitationRequiresReviewAndForgetsBothCredentials() throws {
        var draft = MacJoinDraft()
        let value = CommunityLobby.joinLink(origin: "https://example.org", listing: Self.listings[0])
        draft.accept(value, manual: false)
        let link = try XCTUnwrap(draft.take())
        XCTAssertEqual(link.value, value)
        XCTAssertEqual(link.description, "https://example.org")
        XCTAssertNil(draft.link)
        draft.accept(value, manual: false)
        draft.accept("https://user:password@example.org/join", manual: true)
        XCTAssertNil(draft.link)
        XCTAssertTrue(draft.invalid)
        draft.accept("https://example.org", manual: true)
        XCTAssertEqual(draft.take()?.origin, "https://example.org")
        draft.accept("192.168.0.12", manual: true)
        XCTAssertEqual(draft.take()?.origin, "http://192.168.0.12:46003")
        draft.accept("http://example.org", manual: true)
        XCTAssertNil(draft.link)
    }

    func testFilterPreservesRecommendationOrderAndHidesPrivateFields() {
        let list = Self.listings
        XCTAssertEqual(CommunityView.filtered(list, matching: "  ", onlyActive: true), Array(list.prefix(3)))
        XCTAssertEqual(CommunityView.filtered(list, matching: "  SmIth ", onlyActive: false), [list[3]])
        XCTAssertTrue(CommunityView.filtered(list, matching: "smith", onlyActive: true).isEmpty)
        XCTAssertTrue(CommunityView.filtered(list, matching: list[0].room, onlyActive: false).isEmpty)
    }

    func testEnvironmentSetup() async throws {
        let session = ClusterSession(deviceName: "Studio Mac", command: Self.devices)
        defer { session.shutdown() }
        try await render(EnvironmentsView(session: session), "09-control", dark: false, size: size, both: true)
        try await render(EnvironmentsView(session: session), "09-control-compact", dark: false,
                         size: .init(width: 400, height: size.height))
        try await render(EnvironmentsView(session: session), "10-external", dark: true,
                         size: .init(width: size.width, height: 365)) {
            session.paste("https://example.org/#host=" + String(repeating: "a", count: 32))
        }
        session.discardControllerLink()
        XCTAssertFalse(session.canConnect)
        XCTAssertNil(session.origin)
        session.select(.help)
        await session.helper.discover()
        XCTAssertEqual(session.helper.discovered.count, 2)
        try await render(EnvironmentsView(session: session), "11-help", dark: true, size: .init(width: size.width, height: 432))
        try await render(EnvironmentsView(session: session), "12-compact", dark: false, size: .init(width: 400, height: 432))
        XCTAssertNil(session.helper.status)
        XCTAssertNil(session.status)
    }

    func testReopenWithInvalidPort() async throws {
        let session = ClusterSession(deviceName: "Studio Mac", command: Self.devices)
        defer { session.shutdown() }
        session.hostPortText = "65536"
        XCTAssertFalse(session.canStartHosting)
        try await render(EnvironmentsView(session: session), "09-address", dark: false,
                         size: .init(width: size.width, height: 300))
        XCTAssertEqual(session.hostPortText, "65536")
        session.hostPortText = "46003"
        XCTAssertTrue(session.canStartHosting)
        XCTAssertNil(session.status)
    }

    func testLiveSession() async throws {
        let session = ClusterSession(deviceName: "Studio Mac", command: Self.controller)
        defer { session.shutdown() }
        session.refresh()
        XCTAssertEqual(session.status?.onlineHelperCount, 2)
        try await render(EnvironmentsView(session: session), "13-hosting", dark: false, size: .init(width: size.width, height: 452))
    }

    func testCommunity() async throws {
        let session = ClusterSession(deviceName: "Studio Mac", command: Self.devices)
        defer { session.shutdown() }
        let entries = Self.listings
        func page(_ fetch: @escaping @Sendable (String) async throws -> [PublicSearchListing]) -> CommunityView {
            CommunityView(cluster: session, onOpenEnvironments: {}, origin: CommunityLobby.defaultOrigin, fetch: fetch)
        }
        try await render(page { _ in entries }, "14-community", dark: false, size: communitySize, both: true)
        try await render(page { _ in entries }, "14-compact", dark: true, size: ContentView.minimumSize)
        try await render(page { _ in [] }, "15-empty", dark: true, size: communitySize)
        try await render(page { _ in throw CommunityLobbyError.unavailable(statusCode: 503) },
                         "16-offline", dark: false, size: communitySize)
        XCTAssertNil(session.helper.status)
        session.helper.activeTitle = entries.first?.title
        session.joinHelper(link: CommunityLobby.joinLink(origin: CommunityLobby.defaultOrigin, listing: entries[0]))
        try await render(page { _ in [] }, "17-helping", dark: true, size: communitySize)
        try await render(EnvironmentsView(session: session), "17-session", dark: false,
                         size: .init(width: size.width, height: 288))
        session.closePanel()
        XCTAssertEqual(session.helper.status?.state, .searching)
        session.helper.stop()
        XCTAssertNil(session.helper.status)
        try await render(CameraQrScannerSheet { _ in }, "18-qr", dark: false, fit: true)
    }
}
