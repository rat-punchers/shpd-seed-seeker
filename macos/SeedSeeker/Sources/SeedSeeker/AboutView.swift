// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// scripts/build-macos-app.sh installs the upstream license and notices in Resources.
struct AboutView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var showingLicense = false

    var body: some View {
        VStack(spacing: 0) {
            if showingLicense {
                HStack {
                    Button("Back", systemImage: "chevron.left") { showingLicense = false }
                    Text("GNU General Public License").font(.headline)
                    Spacer()
                }.padding(18)
                Divider()
                ScrollView {
                    Text(licenseText).font(.body.monospaced()).textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading).padding(20)
                }
            } else {
                Moonrise().frame(height: 135)
                    .overlay(alignment: .leading) {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("Seed Seeker").font(.system(size: 30, weight: .bold, design: .serif))
                            Text("Artwork & licenses").font(.headline)
                        }.foregroundStyle(.white).padding(22)
                    }
                ScrollView {
                    VStack(alignment: .leading, spacing: 17) {
                        Text("The item sprites, ring type glyphs, and floor feeling icons are unchanged copies of "
                             + "Shattered Pixel Dungeon’s artwork. Floor feeling icons are from v3.3.8.")
                        VStack(spacing: 10) {
                            attribution("Upstream", "Shattered Pixel Dungeon v\(EngineInfo.shared.shpdVersion)")
                            attribution("Source commit", EngineInfo.shared.shpdCommit)
                            Divider()
                            attribution("Pixel Dungeon", "© 2012–2015 Oleg Dolya")
                            attribution("Shattered Pixel Dungeon", "© 2014–2026 Evan Debenham")
                            attribution("Project", "github.com/00-Evan/shattered-pixel-dungeon")
                            attribution("Bundled notices", "ATTRIBUTION.md and LICENSE.txt in Resources")
                        }.padding(14).insetPanel()
                        VStack(alignment: .leading, spacing: 7) {
                            Text("GNU GPL v3 or later").font(.headline)
                            Text("This program is free software. You may redistribute and modify it under "
                                 + "GPL-3.0-or-later. It comes with no warranty. Source distributions must "
                                 + "retain the license and copyright notices.")
                        }
                        Text("Seed Seeker is an independent utility and is not affiliated with or endorsed by "
                             + "Shattered Pixel Dungeon or its authors. Its interface is original and uses no game UI components.")
                            .font(.callout).foregroundStyle(.secondary)
                    }.padding(20)
                }
            }
            Divider()
            HStack {
                if !showingLicense {
                    Button("Read Full License", systemImage: "doc.text") { showingLicense = true }
                }
                Spacer()
                Button("Done") { dismiss() }
                    .buttonStyle(.borderedProminent).tint(Color.action).keyboardShortcut(.cancelAction)
            }.padding(15)
        }
        .frame(width: 580, height: 630).background(Color.inspector).tint(Color.iris)
    }

    private func attribution(_ label: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 16) {
            Text(label).font(.callout.weight(.medium)).fixedSize()
            Spacer(minLength: 0)
            Text(value).font(.callout).foregroundStyle(.secondary)
                .textSelection(.enabled).multilineTextAlignment(.trailing)
        }
    }

    private var licenseText: String {
        guard let url = GameArtwork.url("LICENSE", "txt"),
              let text = try? String(contentsOf: url, encoding: .utf8) else {
            return "The bundled LICENSE.txt could not be read. The full GNU General Public "
                 + "License v3 is available at https://www.gnu.org/licenses/gpl-3.0.txt"
        }
        return text
    }
}
