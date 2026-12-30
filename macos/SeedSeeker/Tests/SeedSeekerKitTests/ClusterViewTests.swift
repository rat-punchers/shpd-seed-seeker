// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import AppKit
import SwiftUI
import XCTest
@testable import SeedSeekerKit

@MainActor
final class ClusterViewTests: XCTestCase {
    func testControllerAndHelperStatesAtMinimumWindowWidth() async throws {
        let commands = ClusterCommands()
        let session = ClusterSession(deviceName: "Mac", command: commands.send)

        func image() throws -> Data {
            let size = CGSize(width: 400, height: 640)
            let host = NSHostingView(rootView: EnvironmentsView(session: session)
                .frame(width: size.width, height: size.height)
                .background(Color(nsColor: .windowBackgroundColor)))
            let window = NSWindow(contentRect: NSRect(origin: .zero, size: size),
                                  styleMask: [.borderless], backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            window.contentView = host
            defer { window.contentView = nil }
            host.layoutSubtreeIfNeeded()
            let bitmap = try XCTUnwrap(host.bitmapImageRepForCachingDisplay(in: host.bounds))
            host.cacheDisplay(in: host.bounds, to: bitmap)
            return try XCTUnwrap(bitmap.representation(using: .png, properties: [:]))
        }

        let welcome = try image()
        session.select(.help)
        let help = try image()
        session.select(.control)
        commands.state = "online"
        commands.hosting = true
        commands.origin = "http://192.168.1.20:46003"
        session.refresh()
        let hosting = try image()
        commands.hosting = false
        commands.searching = true
        commands.expiry = UInt64(Date.now.addingTimeInterval(300).timeIntervalSince1970 * 1_000)
        session.refresh()
        let current = try image()
        XCTAssertEqual(Set([welcome, help, hosting, current]).count, 4)
        XCTAssertTrue(session.online)
        session.shutdown()
    }
}
#endif
