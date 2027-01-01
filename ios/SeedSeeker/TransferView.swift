// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit

enum TransferAction {
    case share, copy, file, paste(String), export

    @MainActor func perform(_ model: AppModel) {
        switch self {
        case .share: model.share()
        case .copy: model.copySearch()
        case .file: model.showingImporter = true
        case .paste(let text): model.importClipboard(text)
        case .export: model.export()
        }
    }
}

struct TransferView: View {
    let model: AppModel
    let perform: (TransferAction) -> Void
    @Environment(\.dismiss) private var dismiss

    private var controller: SearchController { model.controller }
    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("Current search").font(.headline).foregroundStyle(AppTheme.accent)
                        if model.query.slotCount > 0 {
                            Text(FinderResults.summary(of: model.query)).font(.subheadline).lineLimit(3)
                            Text("Through floor \(model.query.maximumDepth)").font(.footnote).foregroundStyle(.secondary)
                        } else {
                            Text("Add a requirement in Finder to share this search.").font(.subheadline)
                        }
                        Divider()
                        Button { perform(.share) } label: {
                            SettingsRow(symbol: "square.and.arrow.up", tint: AppTheme.accent, title: "Share a link",
                                        caption: "Send the search without its results")
                        }.disabled(model.query.slotCount == 0)
                        Button { perform(.copy) } label: {
                            SettingsRow(symbol: "doc.on.doc", tint: AppTheme.accent, title: "Copy search as JSON",
                                        caption: "Use in another app or the command line")
                        }.disabled(model.query.slotCount == 0)
                    }.fieldPanel()
                    VStack(alignment: .leading, spacing: 12) {
                        Text("Saved results").font(.headline).foregroundStyle(AppTheme.accent)
                        if let query = controller.exportQuery, !controller.results.isEmpty {
                            Text(FinderResults.summary(of: query)).font(.subheadline).lineLimit(3)
                        }
                        Button { perform(.export) } label: {
                            SettingsRow(symbol: "doc.badge.arrow.up", tint: AppTheme.accent, title: "Export results",
                                        caption: controller.results.isEmpty ? "Run a search to save matches"
                                            : "\(controller.results.count) seeds and their original query")
                        }
                        .disabled(controller.isRunning || controller.results.isEmpty)
                    }.fieldPanel()
                    VStack(alignment: .leading, spacing: 12) {
                        Text("Import").font(.headline).foregroundStyle(AppTheme.accent)
                        Text(controller.isRunning ? "Stop the search to import." :
                                "Loading a search or results file replaces the current board and results.")
                            .font(.footnote).foregroundStyle(.secondary)
                        Button { perform(.file) } label: {
                            SettingsRow(symbol: "folder", tint: AppTheme.accent, title: "Choose a file",
                                        caption: "JSON or plain text")
                        }.disabled(controller.isRunning)
                        Divider()
                        HStack {
                            Text("From clipboard").font(.body.weight(.medium))
                            Spacer()
                            PasteButton(payloadType: String.self) { values in perform(.paste(values.first ?? "")) }
                                .buttonStyle(.bordered).disabled(controller.isRunning)
                        }
                    }.fieldPanel()
                }
                .buttonStyle(.plain).frame(maxWidth: 600).padding(18).frame(maxWidth: .infinity)
            }
            .background(AppTheme.background)
            .navigationTitle("Share & transfer").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        }
    }
}
