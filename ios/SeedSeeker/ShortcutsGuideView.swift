// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

/// Keep the guide tied to the action names offered by Shortcuts. Only
/// Control Center needs the extra actions before taking the screenshot.
struct ScreenshotShortcutRecipe {
    enum Destination: String, CaseIterable {
        case peek = "Quick look"
        case report = "Full report"

        var action: String {
            switch self {
            case .peek: "Peek Seed from Screenshot"
            case .report: "Analyze Screenshot"
            }
        }

        var detail: String {
            switch self {
            case .peek: "See early loot and quests without leaving the game."
            case .report: "Open the dungeon in Seed Seeker to explore maps and items."
            }
        }
    }

    enum Trigger: String, CaseIterable {
        case backTap = "Back Tap"
        case actionButton = "Action Button"
        case controlCenter = "Control Center"

        var icon: String {
            switch self {
            case .backTap: "hand.tap"
            case .actionButton: "button.vertical.left.press"
            case .controlCenter: "switch.2"
            }
        }

        var instructions: String {
            switch self {
            case .backTap:
                "In Settings, open Accessibility → Touch → Back Tap. Choose Double Tap or Triple Tap, then select your shortcut."
            case .actionButton:
                "On a supported iPhone, open Settings → Action Button. Choose Shortcut and select your new shortcut."
            case .controlCenter:
                "Open Control Center, tap + and choose Add a Control. Add Shortcut, then select your new shortcut."
            }
        }
    }

    var destination: Destination = .peek
    var trigger: Trigger = .controlCenter

    var steps: [(action: String, detail: String)] {
        var actions: [(String, String)] = []
        if trigger == .controlCenter {
            actions.append(("Hide Control Center", "Close the controls so they won’t cover the seed."))
            actions.append(("Wait", "Set the delay to 1 second."))
        }
        actions.append(("Take Screenshot", "Capture the game with the hero stats window open."))
        actions.append((destination.action, "Select this Seed Seeker action and use the screenshot from the previous step."))
        return actions
    }
}

struct ShortcutsGuideView: View {
    @Environment(\.openURL) private var openURL
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var recipe = ScreenshotShortcutRecipe()
    @State private var unavailable = false

    var body: some View {
        Form {
            Section {
                Picker("Show", selection: $recipe.destination) {
                    ForEach(ScreenshotShortcutRecipe.Destination.allCases, id: \.self) { option in
                        Text(option.rawValue).tag(option)
                    }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .accessibilityLabel("What to show")
                Text(recipe.destination.detail).font(.subheadline).foregroundStyle(.secondary)
                Picker("Run with", selection: $recipe.trigger) {
                    ForEach(ScreenshotShortcutRecipe.Trigger.allCases, id: \.self) { trigger in
                        Label(trigger.rawValue, systemImage: trigger.icon).tag(trigger)
                    }
                }
                .pickerStyle(.menu)
            } header: {
                Text("While playing")
            }

            Section {
                let steps = recipe.steps
                ForEach(steps.indices, id: \.self) { index in
                    let step = steps[index]
                    HStack(alignment: .top, spacing: 12) {
                        Text("\(index + 1)")
                            .font(.caption.monospacedDigit().bold())
                            .foregroundStyle(.black)
                            .frame(minWidth: 24, minHeight: 24)
                            .padding(2)
                            .background(AppTheme.accent, in: .circle)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(step.action).font(.headline)
                            Text(step.detail).font(.subheadline).foregroundStyle(.secondary)
                        }
                        .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(.vertical, 4)
                    .accessibilityElement(children: .combine)
                }
            } header: {
                Text("Add these actions in order")
            } footer: {
                Text("Create a shortcut in Apple Shortcuts and give it a name you’ll recognize, like “Check my seed”.")
            }

            Section {
                Label(recipe.trigger.rawValue, systemImage: recipe.trigger.icon).font(.headline)
                Text(recipe.trigger.instructions).font(.subheadline)
            } footer: {
                Text("Try it with Dungeon Seed visible on the hero stats screen. You can also copy an image and run the Seed Seeker action without an input.")
            }
        }
        .safeAreaInset(edge: .bottom) {
            Button {
                openURL(URL(string: "shortcuts://create-shortcut")!) { accepted in
                    if !accepted { unavailable = true }
                }
            } label: {
                Label("Create in Shortcuts", systemImage: "arrow.up.forward.app")
                    .font(.headline)
                    .frame(maxWidth: .infinity, minHeight: 40)
            }
            .buttonStyle(.glassProminent)
            .padding(.horizontal, typeSize.isAccessibilitySize ? 12 : 20)
            .padding(.vertical, 8)
        }
        .alert("Couldn’t open Shortcuts", isPresented: $unavailable) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("Open Apple Shortcuts and tap + to create your shortcut. Install Shortcuts from the App Store if you removed it.")
        }
        .navigationTitle("Screenshot shortcut")
        .navigationBarTitleDisplayMode(.inline)
    }
}
