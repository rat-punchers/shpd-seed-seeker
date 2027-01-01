// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import UIKit
import XCTest
@testable import SeedSeeker
@testable import SeedSeekerKit

@MainActor
final class NetworkSurfaceTests: XCTestCase {
    func testLocalOnlyGuidanceTracksBindAndActualOriginIndependently() {
        let commands = ClusterCommands()
        let session = ClusterSession(deviceName: "iPhone", command: commands.send)
        session.hostAddress = " 127.42.0.9 "
        XCTAssertTrue(session.bindsToLoopback)
        XCTAssertFalse(session.hasLoopbackOrigin)
        session.hostAddress = "0.0.0.0"
        XCTAssertFalse(session.bindsToLoopback)
        commands.state = "online"
        commands.hosting = true
        for (origin, local) in [("http://127.0.0.1:46003", true), ("http://127.42.0.9", true),
                                ("https://localhost", true), ("https://[::1]", true),
                                ("http://192.168.1.10:46003", false), ("http://100.64.1.9", false),
                                ("https://127.example.org", false)] {
            commands.origin = origin
            session.refresh()
            XCTAssertEqual(session.origin, origin)
            XCTAssertEqual(session.hasLoopbackOrigin, local, origin)
        }
        session.disconnect()
    }

    func testReviewUsesOnlyOriginAndDefersNetworkUntilConsent() throws {
        let commands = ClusterCommands()
        let session = ClusterSession(deviceName: "iPhone", command: commands.send)
        let link = "https://coast.example/join?room=\(String(repeating: "r", count: 24))#join=\(String(repeating: "x", count: 32))"
        let invite = try XCTUnwrap(HelperInvitation.parse(link))
        XCTAssertEqual(invite.link.origin, "https://coast.example")
        XCTAssertNotNil(invite.caution)
        XCTAssertFalse(String(reflecting: invite).contains("#join"))
        XCTAssertFalse(String(reflecting: invite).contains("?room"))
        XCTAssertNil(HelperInvitation.parse(commands.host))
        XCTAssertNil(HelperInvitation.parse("https://example.com/"))
        XCTAssertNotNil(HelperInvitation.parse("https://example.com/", allowHTTPSOrigin: true))
        XCTAssertNil(HelperInvitation.parse("https://alice@example.com", allowHTTPSOrigin: true))
        XCTAssertNotNil(HelperInvitation.parse("192.168.1.20")?.caution)
        XCTAssertNil(HelperInvitation.parse("http://example.com/join"))
        XCTAssertTrue(commands.types.isEmpty)
        invite.join(session, workers: 0, community: true)
        XCTAssertTrue(commands.types.isEmpty)
        session.helper.name = ""
        invite.join(session, workers: 1, community: true)
        XCTAssertTrue(commands.types.isEmpty)
        session.helper.name = "iPhone"
        invite.join(session, workers: 1, community: true)
        XCTAssertEqual(commands.types, ["join"])
        XCTAssertEqual(session.helper.host, "https://coast.example")
        session.enterBackground()
        XCTAssertNil(session.helper.host)
        XCTAssertEqual(commands.types, ["join", "leave"])
    }

    func testWorkerLimitAndBlockedSession() throws {
        let commands = ClusterCommands()
        let session = ClusterSession(deviceName: "iPhone", command: commands.send)
        session.helper.communityLimit = Int.max
        XCTAssertEqual(session.helper.capacity, session.helper.maxWorkers)
        session.helper.communityLimit = 0
        XCTAssertEqual(session.helper.communityLimit, 1)
        commands.state = "online"
        session.refresh()
        let invite = try XCTUnwrap(HelperInvitation.parse("192.168.1.7"))
        invite.join(session, workers: 1, community: false)
        XCTAssertEqual(commands.types, ["controller"])
        session.disconnect()
    }

    func testPrivateLobbyDoesNotLoadUntilOpenedAndDropsListingsOnClose() async {
        let board = PublicBoard { _ in
            [PublicSearchListing(room: String(repeating: "r", count: 24), joinToken: String(repeating: "x", count: 32),
                                 title: "Wand hunt", helpers: 2, searching: true, updatedAt: 0)]
        }
        await board.refresh()
        XCTAssertTrue(board.listings.isEmpty)
        board.browsing = true
        await board.refresh()
        XCTAssertEqual(board.listings.first?.title, "Wand hunt")
        board.close()
        XCTAssertTrue(board.listings.isEmpty)
        XCTAssertFalse(board.browsing)
        XCTAssertFalse(board.refreshing)
    }

    func testLobbyFailureExposesNoRawRequestData() async {
        let board = PublicBoard { _ in throw URLError(.badURL, userInfo: [NSLocalizedDescriptionKey: "#join=private"]) }
        board.browsing = true
        await board.refresh()
        XCTAssertNotNil(board.error)
        XCTAssertFalse(board.error?.contains("private") ?? true)
        XCTAssertFalse(board.refreshing)
        board.close()
        XCTAssertNil(board.error)
    }

    func testPanelsAcrossCompactWideAndAccessibilityLayouts() throws {
        for image in ["NightMarket", "SignalFire", "Lighthouse"] { XCTAssertNil(UIImage(named: image)) }
        let commands = ClusterCommands()
        let session = ClusterSession(deviceName: "iPad", command: commands.send)
        session.select(.help)
        let invite = try XCTUnwrap(HelperInvitation.parse("192.168.1.23:46003"))
        let views: [AnyView] = [
            AnyView(ControllerSetup(session: session)),
            AnyView(HelperSetup(session: session)),
            AnyView(iOSCommunityView(cluster: session, onOpenEnvironments: {})),
            AnyView(JoinReview(session: session, invite: invite, community: false)),
            AnyView(BlanketGuide()), AnyView(AppSettingsView()), AnyView(AboutView())
        ]
        for (width, size) in [(375.0, DynamicTypeSize.large), (1024.0, .large), (375.0, .accessibility2)] {
            for view in views {
                let host = UIHostingController(rootView: view.environment(\.dynamicTypeSize, size))
                host.view.frame = CGRect(x: 0, y: 0, width: width, height: 822)
                host.view.setNeedsLayout()
                host.view.layoutIfNeeded()
                let fit = host.sizeThatFits(in: host.view.bounds.size)
                XCTAssertGreaterThan(fit.height, 0)
                XCTAssertLessThanOrEqual(fit.width, width + 1)
            }
        }
        XCTAssertTrue(commands.types.isEmpty)
    }

    func testPublicBoardStatesUseOnlyInjectedTransport() async throws {
        let commands = ClusterCommands()
        let session = ClusterSession(deviceName: "iPad", command: commands.send)
        let states = ["Active", "Empty", "Unavailable"]
        for state in states {
            let board = PublicBoard { _ in
                switch state {
                case "Unavailable": throw CommunityLobbyError.unavailable(statusCode: 503)
                case "Empty": return []
                default:
                    return ["Ring of Wealth +2", "Fireblast and Frost", "Dried Rose before floor 4"].enumerated().map { i, name in
                        PublicSearchListing(room: String(repeating: String(i), count: 24), joinToken: String(repeating: "x", count: 32),
                                            title: name, helpers: i, searching: i < 2, updatedAt: 1)
                    }
                }
            }
            board.browsing = true
            await board.refresh()
            XCTAssertEqual(board.listings.count, state == "Active" ? 3 : 0)
            XCTAssertEqual(board.error != nil, state == "Unavailable")
            let view = iOSCommunityView(cluster: session, board: board, onOpenEnvironments: {})
            try capture(view, width: 1024, name: "Lobby-\(state)-tablet-fixture")
            board.close()
        }
        XCTAssertTrue(commands.types.isEmpty)
    }

    func testDashboardAndReviewRenderWithIsolatedController() throws {
        let commands = ClusterCommands()
        commands.state = "online"
        commands.searching = true
        commands.hosting = true
        let session = ClusterSession(deviceName: "iPhone") { data in
            let result = try commands.send(data)
            guard var values = try JSONSerialization.jsonObject(with: result) as? [String: Any] else { return result }
            if values["state"] as? String == "ready" {
                values["state"] = "searching"
                values["tested"] = 23418
                values["matches"] = 3
                values["active"] = 1
                values["rate"] = 741.2
                values["name"] = "iPhone"
            } else if values["state"] as? String == "online" {
                values["tested"] = 1500
            }
            return try JSONSerialization.data(withJSONObject: values)
        }
        session.refresh()
        let status = try XCTUnwrap(session.status)
        let live = ControllerDashboard(session: session, status: status)
        try capture(live, width: 1024, name: "Controller-tablet-fixture")
        session.disconnect()
        let review = try XCTUnwrap(HelperInvitation.parse("192.168.1.23:46003"))
        try capture(JoinReview(session: session, invite: review, community: false), width: 402, name: "Review-phone-fixture")
        review.join(session, workers: 1, community: false)
        let helper = try XCTUnwrap(session.helper.status)
        try capture(HelpingDashboard(helper: session.helper, status: helper), width: 402, name: "Helping-phone-fixture")
        session.helper.stop()
    }

    private func capture<V: View>(_ view: V, width: CGFloat, name: String) throws {
        let light = name.contains("Review-") || name.contains("Lobby-Active") || name.contains("Lobby-Empty")
        let content = view.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .background(AppTheme.background).environment(\.colorScheme, light ? .light : .dark).tint(AppTheme.accent)
        let host = UIHostingController(rootView: content)
        host.overrideUserInterfaceStyle = light ? .light : .dark
        host.view.frame = CGRect(x: 0, y: 0, width: width, height: 830)
        host.view.setNeedsLayout()
        host.view.layoutIfNeeded()
        XCTAssertGreaterThan(host.sizeThatFits(in: host.view.bounds.size).height, 0)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 2
        let image = UIGraphicsImageRenderer(bounds: host.view.bounds, format: format).image { _ in
            host.view.drawHierarchy(in: host.view.bounds, afterScreenUpdates: true)
        }
        let attachment = XCTAttachment(uniformTypeIdentifier: "public.png", name: name + ".png",
                                       payload: try XCTUnwrap(image.pngData()), userInfo: nil)
        attachment.lifetime = .keepAlways
        add(attachment)
    }
}
