// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct AppSettingsView: View {
    @Environment(\.dismiss) private var dismiss
    @AppStorage("compactChips") private var compactChips = false
    @AppStorage(AppModel.scoutUsesAnalyzeBetaKey) private var scoutUsesAnalyzeBeta = true
    @State private var showingAbout = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private static let feedback = URL(
        string: "https://github.com/rat-punchers/shpd-seed-seeker/issues/new?template=scout-beta-feedback.yml"
    )!

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 16) {
                    VStack(alignment: .leading, spacing: 12) {
                        HStack {
                            if let wand = ItemCatalog.findById("wand_fireblast") {
                                ItemSpriteView(item: wand, pointSize: compactChips ? 22 : 32)
                            }
                            Text("Wand of Fireblast").font(compactChips ? .caption : .subheadline.weight(.medium))
                            Text("+3").font(.caption.bold()).foregroundStyle(AppTheme.upgrade)
                        }
                        .padding(.horizontal, compactChips ? 12 : 17).padding(.vertical, compactChips ? 6 : 10)
                        .background(AppTheme.raised, in: .capsule)
                        .frame(maxWidth: .infinity, minHeight: 64)
                        .background(AppTheme.background, in: .rect(cornerRadius: 15))
                        .accessibilityHidden(true)
                        .animation(AppTheme.glassSpring(reduceMotion), value: compactChips)
                        SettingsToggle(title: "Compact chips", supporting: "Fit more requirements on each line in Finder.",
                                       isOn: $compactChips)
                    }.fieldPanel()
                    VStack(alignment: .leading, spacing: 10) {
                        SettingsToggle(title: "Use Analyze", supporting: "Turn off the beta to return to Classic Scout.",
                                       isOn: $scoutUsesAnalyzeBeta)
                        Divider()
                        NavigationLink { ShortcutsGuideView() } label: {
                            SettingsRow(symbol: "rectangle.on.rectangle.angled", tint: AppTheme.teal,
                                        title: "Screenshot Shortcut setup", caption: "Action Button, Back Tap or Control Center")
                        }
                        Divider()
                        Link(destination: Self.feedback) {
                            SettingsRow(symbol: "bubble.left.and.bubble.right", tint: AppTheme.lavender,
                                        title: "Send beta feedback", caption: "Open a Scout issue on GitHub", external: true)
                        }
                    }.fieldPanel()
                    Button { showingAbout = true } label: {
                        SettingsRow(symbol: "info.circle", tint: AppTheme.accent,
                                    title: "About & licenses", caption: "Seed Seeker · SHPD v\(EngineInfo.shared.shpdVersion)")
                            .fieldPanel()
                    }
                }
                .buttonStyle(.plain).frame(maxWidth: 620).padding(18)
                .frame(maxWidth: .infinity)
            }
            .background(AppTheme.background)
            .navigationTitle("App settings").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
            .sheet(isPresented: $showingAbout) { AboutView() }
        }
    }
}

struct SettingsRow: View {
    let symbol: String
    let tint: Color
    let title: String
    let caption: String
    var external = false
    var body: some View {
        HStack(spacing: 13) {
            Image(systemName: symbol).font(.title3).foregroundStyle(tint)
                .frame(width: 42, height: 42).background(tint.opacity(0.13), in: .rect(cornerRadius: 13))
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(.body.weight(.semibold)).foregroundStyle(.primary)
                Text(caption).font(.footnote).foregroundStyle(.secondary)
            }.fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            Image(systemName: external ? "arrow.up.right" : "chevron.right")
                .font(.caption.bold()).foregroundStyle(.secondary)
        }
        .padding(.vertical, 5).multilineTextAlignment(.leading)
        .contentShape(.rect)
    }
}

extension View {
    func fieldPanel() -> some View {
        frame(maxWidth: .infinity, alignment: .leading)
            .padding(16).background(AppTheme.surface, in: .rect(cornerRadius: 20))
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
            }.padding(.vertical, 6)
        }.tint(AppTheme.teal)
    }
}
