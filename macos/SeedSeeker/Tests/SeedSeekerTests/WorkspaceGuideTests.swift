// SPDX-License-Identifier: GPL-3.0-or-later
import XCTest
@testable import SeedSeeker

@MainActor final class WorkspaceGuideTests: XCTestCase {
    func testSearchIncludesGroupAndKeyInEitherOrder() {
        XCTAssertEqual(WorkspaceGuide.matches("  MAP  results ").map(\.keys), ["J / K"])
        XCTAssertEqual(WorkspaceGuide.matches("⌘O import").count, 2)
        XCTAssertEqual(WorkspaceGuide.matches("   ").count, WorkspaceGuide.shortcuts.count)
        XCTAssertEqual(WorkspaceGuide.matches("clipboard").map(\.keys), ["⇧⌘O"])
        XCTAssertTrue(WorkspaceGuide.matches("unbound action").isEmpty)
        XCTAssertEqual(Set(WorkspaceGuide.shortcuts.map(\.id)).count, WorkspaceGuide.shortcuts.count)
    }
}
