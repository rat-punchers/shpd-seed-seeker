// SPDX-License-Identifier: GPL-3.0-or-later
import AppKit
import SwiftUI
import XCTest
@testable import SeedSeeker
@testable import SeedSeekerKit

@MainActor
final class ClusterWindowTests: XCTestCase {
    func testOnlyTheOwningWindowStopsItsSearchAndTheControllerSurvives() async throws {
        let cluster = ClusterSession(deviceName: "Mac") { _ in
            Data("""
            {"state":"online","origin":null,"error":null,"local":true,"searching":false,
             "waiting":false,"tested":0,"matches":0,"rate":0,"localTested":0,"localMatches":0,
             "localRate":0,"invite":null,"peers":[]}
            """.utf8)
        }
        cluster.openPanel()
        defer { cluster.shutdown() }
        let controller = SearchController(cluster: cluster)
        func window() -> NSWindow {
            let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 240, height: 80),
                                  styleMask: [.borderless], backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            return window
        }
        let owner = window(), other = window()
        let host = NSHostingView(rootView: Text("Finder").modifier(CancelFindOnClose(window: owner, controller: controller)))
        owner.contentView = host
        defer { owner.contentView = nil }
        host.layoutSubtreeIfNeeded()
        let query = SavedQuery(requirements: [try ItemRequirement(key: 1, item: nil, upgrade: 2, kind: .wand)])
        controller.start(try query.searchRequest())
        other.close()
        XCTAssertTrue(controller.hasPendingSearch)
        owner.close()
        XCTAssertFalse(controller.hasPendingSearch)
        // Ensure no real native traversal is launched even if the assertion fails.
        if controller.hasPendingSearch { controller.cancel() }
        await controller.waitUntilSettled()
        XCTAssertEqual(controller.state, .cancelled)
        XCTAssertTrue(cluster.online)
        XCTAssertFalse(cluster.hasFinders)
    }
}
