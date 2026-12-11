// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

/// Navigation title menu items that switch between and close the open seeds,
/// in place of a strip of tab chips.
struct AnalyzeSessionMenu: View {
    @Bindable var model: AnalyzeModel

    var body: some View {
        if let active = model.active {
            Picker("Open seeds", selection: selection) {
                ForEach(model.sessions) { session in
                    Text(session.title).tag(Optional(session.id))
                }
            }
            .pickerStyle(.inline)
            Section {
                Button("Close Seed", systemImage: "xmark", role: .destructive) {
                    model.close(active.id)
                }
                if model.sessions.count > 1 {
                    Button("Close Others", systemImage: "xmark.square") {
                        for session in model.sessions where session.id != active.id {
                            model.close(session.id)
                        }
                    }
                }
            }
        }
    }

    private var selection: Binding<AnalyzeSession.ID?> {
        Binding(
            get: { model.activeID },
            set: { id in if let id { model.select(id) } }
        )
    }
}
