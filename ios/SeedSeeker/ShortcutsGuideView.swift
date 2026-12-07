// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

/// Step-by-step guide for triggering screenshot OCR from Apple Shortcuts,
/// Action Button, Back Tap, or Control Center while playing SHPD.
struct ShortcutsGuideView: View {
    @Environment(\.openURL) private var openURL

    private static let shortcutsURL = URL(string: "shortcuts://")!

    var body: some View {
        Form {
            Section {
                stepRow(
                    number: "1",
                    title: "Create a Shortcut",
                    detail: "Open Apple Shortcuts, tap +, and name it “Analyze Seed”."
                )
                stepRow(
                    number: "2",
                    title: "Hide Control Center + Wait (1s)",
                    detail: "Recommended when launching from Control Center so the menu fully dismisses before capture."
                )
                stepRow(
                    number: "3",
                    title: "Add Take Screenshot",
                    detail: "Captures the active hero stats window showing the Dungeon Seed."
                )
                stepRow(
                    number: "4",
                    title: "Add Analyze Screenshot",
                    detail: "Search Seed Seeker and pick Analyze Screenshot (opens the full report) or Peek Seed from Screenshot (quick popup without leaving the game). Avoid Analyze Seed Code, which takes text."
                )
            } header: {
                Text("Build the Shortcut")
            } footer: {
                Text("If you copy a screenshot to the clipboard first, Analyze Screenshot also reads it automatically when no image input is passed.")
            }

            Section("Quick triggers") {
                triggerRow(
                    icon: "button.vertical.left.press",
                    title: "Action Button",
                    detail: "Settings → Action Button → Shortcut → Analyze Seed."
                )
                triggerRow(
                    icon: "hand.tap",
                    title: "Back Tap",
                    detail: "Settings → Accessibility → Touch → Back Tap → Double or Triple Tap → Analyze Seed."
                )
                triggerRow(
                    icon: "slider.horizontal.3",
                    title: "Control Center",
                    detail: "Swipe down from top-right → + → Add a Control → Shortcut → Analyze Seed."
                )
            }

            Section {
                Button {
                    openURL(Self.shortcutsURL)
                } label: {
                    Label("Open Shortcuts app", systemImage: "arrow.up.forward.app")
                        .font(.headline)
                        .frame(maxWidth: .infinity, alignment: .center)
                }
            }
        }
        .navigationTitle("Screenshot Shortcut")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func stepRow(number: String, title: String, detail: String) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Text(number)
                .font(.caption.monospaced().weight(.bold))
                .foregroundStyle(.black)
                .frame(width: 22, height: 22)
                .background(AppTheme.accent, in: Circle())
                .padding(.top, 2)
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(.headline)
                Text(detail)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.vertical, 4)
    }

    private func triggerRow(icon: String, title: String, detail: String) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: icon)
                .font(.body.weight(.semibold))
                .foregroundStyle(AppTheme.accent)
                .frame(width: 24)
                .padding(.top, 2)
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(.headline)
                Text(detail)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.vertical, 4)
    }
}
