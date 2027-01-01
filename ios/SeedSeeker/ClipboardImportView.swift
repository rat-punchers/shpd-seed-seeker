import SeedSeekerKit
import SwiftUI

/// The system paste control supplies user-authorized text even when direct
/// cross-app pasteboard reads are denied. Never reread the pasteboard here.
struct ClipboardImportView: View {
    @Environment(\.dismiss) private var dismiss
    let onPaste: (String) -> Void

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    Label("Search or results JSON", systemImage: "doc.on.clipboard")
                        .font(.headline).foregroundStyle(AppTheme.accent)
                    Text("Paste to replace the current search and results. Seed Seeker only reads what you paste.")
                        .font(.subheadline).foregroundStyle(.secondary)
                    PasteButton(payloadType: String.self) { values in
                        onPaste(values.first ?? "")
                    }
                    .controlSize(.large).buttonStyle(.bordered)
                    .frame(maxWidth: .infinity)
                }.fieldPanel().padding(18)
            }.background(AppTheme.background)
            .navigationTitle("Import from clipboard")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close") { dismiss() }
                }
            }
        }
        .presentationDetents([.height(310), .large])
        .presentationDragIndicator(.visible)
    }
}
