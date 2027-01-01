// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct AboutView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var licenseText = ""

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    KeepTitle(title: "Seed Seeker", subtitle: "Version \(appVersion)", artwork: "Moonkeep")
                    VStack(alignment: .leading, spacing: 20) {
                        Link(destination: URL(string: "https://github.com/rat-punchers/shpd-seed-seeker")!) {
                            HStack(spacing: 14) {
                                Image("AppIconPreview").resizable().scaledToFit().frame(width: 58, height: 58)
                                    .clipShape(.rect(cornerRadius: 16)).accessibilityHidden(true)
                                VStack(alignment: .leading, spacing: 5) {
                                    Text("Project on GitHub").font(.headline)
                                    Text("Rust engine · SHPD v\(EngineInfo.shared.shpdVersion)")
                                        .font(.footnote).foregroundStyle(.secondary)
                                }
                                Spacer()
                                Image(systemName: "arrow.up.right")
                            }.fieldPanel()
                        }
                        VStack(alignment: .leading, spacing: 14) {
                            Text("Credits").font(.title2.bold())
                            Text("Seed Seeker reimplements Shattered Pixel Dungeon’s generation. Elektrochecker’s shpd-seed-finder is the reference for parity tests.")
                                .font(.subheadline).foregroundStyle(.secondary)
                            attribution("Pixel Dungeon", value: "© 2012–2015 Oleg Dolya / Watabou",
                                        url: "https://github.com/watabou/pixel-dungeon")
                            attribution("Shattered Pixel Dungeon", value: "© 2014–2026 Evan Debenham",
                                        url: "https://github.com/00-Evan/shattered-pixel-dungeon")
                        }.fieldPanel()
                        VStack(alignment: .leading, spacing: 12) {
                            Text("License & identity").font(.headline)
                            Text("GPL-3.0-or-later. Includes a derived generation implementation and an unchanged item atlas from Shattered Pixel Dungeon.")
                                .font(.subheadline).foregroundStyle(.secondary)
                            NavigationLink {
                                ScrollView {
                                    Text(licenseText).font(.system(.caption, design: .monospaced))
                                        .textSelection(.enabled).padding(18)
                                }.background(AppTheme.background).navigationTitle("Full license")
                            } label: {
                                Label("Read full license", systemImage: "doc.plaintext").frame(minHeight: 44)
                            }
                            DisclosureGroup("Build details") {
                                VStack(alignment: .leading, spacing: 8) {
                                    attribution("Upstream", value: "Shattered Pixel Dungeon v\(EngineInfo.shared.shpdVersion)")
                                    attribution("Release JAR SHA-256", value: EngineInfo.shared.shpdCommit)
                                    attribution("Atlas SHA-256", value: "4774791518f960a4…7e8e7b5706")
                                    attribution("Icon SHA-256", value: "38df728d32842d9f…24d7eb9b72")
                                }.frame(maxWidth: .infinity, alignment: .leading)
                            }
                        }.fieldPanel()
                    }.padding(.horizontal, 18).padding(.bottom, 18)
                }.frame(maxWidth: 620).frame(maxWidth: .infinity)
            }
            .background(AppTheme.background)
            .navigationTitle("About & licenses")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .task { licenseText = loadLicense() }
        }
    }

    private var appVersion: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
    }

    private func attribution(_ label: String, value: String, url: String? = nil) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            if let url, let destination = URL(string: url) {
                Link(label, destination: destination).font(.caption)
            } else {
                Text(label).font(.caption).foregroundStyle(.tint)
            }
            Text(value).font(.subheadline).foregroundStyle(.secondary).textSelection(.enabled)
        }
        .padding(.vertical, 3)
    }

    private func loadLicense() -> String {
        do {
            guard let url = Bundle.main.url(forResource: "LICENSE-ShatteredPixelDungeon", withExtension: "txt") else {
                throw CocoaError(.fileNoSuchFile)
            }
            return try String(contentsOf: url, encoding: .utf8)
        } catch {
            return "License text could not be loaded: \(error.localizedDescription)"
        }
    }
}
