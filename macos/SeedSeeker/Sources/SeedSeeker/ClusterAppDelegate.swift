// SPDX-License-Identifier: GPL-3.0-or-later
import AppKit
import SeedSeekerKit
import SwiftUI

/// The connection can outlive every open window, including Environments.
@MainActor
final class ClusterAppDelegate: NSObject, NSApplicationDelegate {
    let cluster = ClusterSession(deviceName: "Mac")

    func applicationWillTerminate(_ notification: Notification) {
        cluster.shutdown()
    }
}

/// Closing a Finder window stops only its own operation. Hiding the app or
/// opening and closing Environments leaves it running.
struct CancelFindOnClose: ViewModifier {
    let window: NSWindow?
    let controller: SearchController

    func body(content: Content) -> some View {
        content.onReceive(NotificationCenter.default.publisher(for: NSWindow.willCloseNotification)) { notice in
            guard let window, notice.object as? NSWindow === window else { return }
            controller.cancel()
        }
    }
}
