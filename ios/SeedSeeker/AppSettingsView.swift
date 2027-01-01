// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct AppSettingsView: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @AppStorage("compactChips") private var compactChips = false
    @AppStorage(AppModel.scoutUsesAnalyzeBetaKey) private var scoutUsesAnalyzeBeta = true

    private static let scoutBetaFeedbackURL = URL(
        string: "https://github.com/rat-punchers/shpd-seed-seeker/issues/new?template=scout-beta-feedback.yml"
    )!

    var body: some View {
        NavigationStack {
            Form {
                Section("Appearance") {
                    SettingsToggle(
                        title: "Compact chips",
                        supporting: "Shorter chips with smaller sprites and text, so more of the board fits on a line.",
                        isOn: $compactChips
                    )
                }
                Section("Analyze") {
                    SettingsToggle(
                        title: "Scout beta (Analyze)",
                        supporting: "Seed report, floor descent, and screenshot OCR in the Analyze tab. Turn off to restore Classic Scout.",
                        isOn: $scoutUsesAnalyzeBeta
                    )
                    NavigationLink(destination: ShortcutsGuideView()) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Screenshot Shortcut setup").font(.headline)
                            Text("Capture from SHPD via Action Button, Back Tap, or Control Center.")
                                .font(.subheadline).foregroundStyle(.secondary)
                        }.padding(.vertical, 4)
                    }
                    Button { openURL(Self.scoutBetaFeedbackURL) } label: {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Send Scout beta feedback").font(.headline)
                            Text("Opens a GitHub issue template for the Scout Analyze beta.")
                                .font(.subheadline).foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        .padding(.vertical, 4)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(.rect)
                    }.buttonStyle(.plain)
                }
            }
            .scrollContentBackground(.hidden)
            .background(AppTheme.background)
            .navigationTitle("App settings")
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }
}

struct SettingsToggle: View {
    let title: String
    let supporting: String
    @Binding var isOn: Bool

    var body: some View {
        Toggle(isOn: $isOn) {
            VStack(alignment: .leading, spacing: 5) {
                Text(title).font(.headline)
                Text(supporting).font(.subheadline).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.vertical, 6)
        }
    }
}
