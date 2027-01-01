// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

struct ReportStateView: View {
    let session: AnalyzeSession
    let onPersist: () -> Void

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                KeepTitle(title: session.loading ? "Exploring…" : (session.cancelled ? "Analysis cancelled" : "Couldn’t analyze"),
                          subtitle: session.displaySeedCode, artwork: "Stargate")
                VStack(spacing: 16) {
                    if session.loading {
                        ProgressView("Generating the dungeon")
                        Button("Cancel analysis", role: .destructive) { session.cancel() }
                            .buttonStyle(.bordered)
                    } else {
                        Text(session.error ?? "Try again to generate this seed’s report.")
                            .font(.subheadline).foregroundStyle(.secondary)
                        Button("Retry", systemImage: "arrow.clockwise") { session.load(onComplete: onPersist) }
                            .buttonStyle(.bordered)
                    }
                }
                .frame(maxWidth: .infinity).fieldPanel().padding(.horizontal, 18)
            }.frame(maxWidth: 560).frame(maxWidth: .infinity)
        }
    }
}
