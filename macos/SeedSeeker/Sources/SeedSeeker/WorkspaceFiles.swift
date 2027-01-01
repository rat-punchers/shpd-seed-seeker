import SeedSeekerKit
import SwiftUI

extension ContentView {
    /// The results' file actions, in the window toolbar: import, export,
    /// clear, and copies of the query being edited (a link, or its JSON).
    @ToolbarContentBuilder var toolbarItems: some ToolbarContent {
        ToolbarItem(placement: .principal) {
            Picker("Workspace", selection: $workspaceTab) {
                Text("Finder").tag(WorkspaceTab.finder)
                Text("Community").tag(WorkspaceTab.community)
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .frame(width: 200)
        }
        if workspaceTab == .finder {
            ToolbarItemGroup(placement: .primaryAction) {
                Menu("Import", systemImage: "square.and.arrow.down") {
                    Button("From File…", systemImage: "doc") { showingImporter = true }
                    Button("From Clipboard", systemImage: "doc.on.clipboard") { importClipboard() }
                }
                .help("Import results or a search from a file or the clipboard")
                .disabled(controller.isRunning)
                Button("Export…", systemImage: "square.and.arrow.up", action: beginExport)
                    .help("Export results and their original query")
                    .disabled(controller.isRunning || controller.results.isEmpty || controller.exportQuery == nil)
                Button("Clear", systemImage: "trash") { confirmClear = true }
                    .help("Clear results").disabled(!controller.canClearResults)
            }
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    Button("Review & Share…", systemImage: "square.and.arrow.up") { showingShare = true }
                    Divider()
                    Button("Copy Link", systemImage: "link", action: copyQueryLink)
                    Button("Copy Search as JSON", systemImage: "curlybraces", action: copySearch)
                } label: {
                    Label(copied == nil ? "Copy Link" : "Copied", systemImage: copied == nil ? "link" : "checkmark")
                } primaryAction: { copyQueryLink() }
                .help("Copy a link to this search").disabled(controller.isRunning)
            }
        } else {
            ToolbarItemGroup(placement: .primaryAction) {
                Button("Environments", systemImage: "network", action: openEnvironments)
                    .help("Control a private search or help another device")
                Button("Keyboard Shortcuts", systemImage: "keyboard") { showingShortcuts = true }
                    .help("Keyboard shortcuts  ⌘/")
            }
        }
    }

    func beginExport() {
        // Export the query snapshot captured when the results were produced
        // (at search start or import), never the live editor state.
        guard !controller.isRunning, let query = controller.exportQuery,
              !controller.results.isEmpty else { return }
        let appVersion = Bundle.main
            .object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "dev"
        let text = ResultsExport.encode(query, seeds: controller.results.map(\.seed),
                                        appVersion: appVersion, trinkets: controller.results.map(\.selectedTrinket))
        guard !text.isEmpty else {
            transferError = "Couldn’t export these results. Check the original search and try again."
            return
        }
        exportDocument = ResultsFileDocument(text: text)
    }

    /// Applies the query carried by a `seedseeker://` link (URL-scheme
    /// registration only works from the built app bundle, not `swift run`).
    func openQueryLink(_ url: URL) {
        guard !controller.isRunning else {
            transferError = "Stop the search before opening a query link."
            return
        }
        do {
            apply(try DeepLink.decode(url.absoluteString))
        } catch {
            transferError = (error as? LocalizedError)?.errorDescription
                ?? "This link does not contain a valid Seed Seeker query."
        }
    }

    /// Encodes the query as currently edited (unlike export, which snapshots
    /// the query behind the results) and puts the web link on the pasteboard.
    func copyQueryLink() {
        copyQuery(.link) { try DeepLink.encodeLink(for: $0) }
    }

    /// Puts the query as currently edited on the pasteboard as its JSON
    /// document.
    func copySearch() {
        copyQuery(.search) { try ResultsExport.queryDocument(for: $0) }
    }

    func copyQuery(_ kind: CopiedQuery, as encode: (SavedQuery) throws -> String) {
        do {
            let text = try encode(draft)
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
            // Brief checkmark in the toolbar icon as the "copied" feedback.
            copied = kind
            copiedReset?.cancel()
            copiedReset = Task {
                try? await Task.sleep(for: .seconds(1.5))
                guard !Task.isCancelled else { return }
                copied = nil
            }
        } catch {
            // A list the shared core finds a problem with says which, in its
            // words, rather than the link encoder's blanket refusal.
            transferError = draft.board.problems.first?.message
                ?? (error as? LocalizedError)?.errorDescription
                ?? (kind == .link ? "The current query could not be turned into a link."
                    : "The current query could not be copied.")
        }
    }

    func importResults(from url: URL) {
        importResults {
            let accessing = url.startAccessingSecurityScopedResource()
            defer { if accessing { url.stopAccessingSecurityScopedResource() } }
            let limit = EngineInfo.shared.resultsFileMaxBytes
            let file = try FileHandle(forReadingFrom: url)
            defer { try? file.close() }
            let data = try file.read(upToCount: limit + 1) ?? Data()
            guard data.count <= limit else { throw ResultsExportError("This file exceeds the engine’s import size limit.") }
            guard let text = String(data: data, encoding: .utf8) else {
                throw ResultsExportError("This is not a Seed Seeker results file (not UTF-8 text).")
            }
            return text
        }
    }

    func importClipboard() {
        guard !controller.isRunning else { return }
        guard let text = NSPasteboard.general.string(forType: .string),
              !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            transferError = "The clipboard has no text. Copy a search link, search JSON or results JSON and try again."
            return
        }
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.contains("#q=") || trimmed.hasPrefix("seedseeker://") {
            do { apply(try DeepLink.decode(trimmed)) }
            catch { transferError = error.localizedDescription }
            return
        }
        importResults { text }
    }

    func importResults(readText: @escaping @Sendable () throws -> String) {
        guard !controller.isRunning else {
            transferError = "Stop the search before importing results."
            return
        }
        Task {
            // Read and parse the untrusted JSON off the main actor.
            let outcome: Result<ResultsExport.Imported, any Error> = await Task.detached {
                do {
                    return .success(try ResultsExport.decode(readText()))
                } catch {
                    return .failure(error)
                }
            }.value
            switch outcome {
            case .success(let imported):
                // A search may have started while the import was being read or decoded.
                guard !controller.isRunning else {
                    transferError = "Stop the search before importing results."
                    return
                }
                apply(imported.query)
                // A copied search restores the query alone, as a link does.
                if imported.bareQuery { return }
                showLibrary = false
                controller.loadImported(seeds: imported.seeds, dropped: imported.dropped,
                                       query: imported.query, trinkets: imported.trinkets)
                let engineVersion = EngineInfo.shared.shpdVersion
                if let fileVersion = imported.shpdVersion, fileVersion != engineVersion {
                    transferError = "Imported \(controller.results.count) seeds. Note: this JSON was " +
                        "made for Shattered Pixel Dungeon v\(fileVersion); this app targets " +
                        "v\(engineVersion), so the seeds may generate differently."
                }
            case .failure(let error):
                transferError = (error as? LocalizedError)?.errorDescription
                    ?? "The results could not be imported."
            }
        }
    }

    func savePreset(name: String) {
        let cleanName = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanName.isEmpty else { return }
        let query = draft
        if let index = userPresets.firstIndex(where: { $0.name.localizedCaseInsensitiveCompare(cleanName) == .orderedSame }) {
            userPresets[index].query = query
        } else {
            userPresets.append(QueryPreset(name: cleanName, query: query))
        }
        savedPresetsJSON = PresetPersistence.encode(userPresets) ?? ""
    }

    func deletePreset(_ preset: QueryPreset) {
        userPresets.removeAll { $0.id == preset.id }
        savedPresetsJSON = PresetPersistence.encode(userPresets) ?? ""
    }
}
