// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UniformTypeIdentifiers
import UIKit

extension AppModel {
    func open(_ url: URL) {
        if url.isFileURL {
            if isImageURL(url) {
                openImageFile(url)
                return
            }
            importFile(url)
            return
        }
        if url.scheme?.lowercased() == DeepLink.scheme,
           url.host?.lowercased() == "analyze-screenshot" {
            // On a cold launch the scene may already have consumed the
            // group inbox. Never substitute a different image in that case.
            consumePendingScreenshot(allowPasteboard: ScreenshotInbox.allowsPasteboard(from: url))
            return
        }
        if let seedLink = AnalyzeSeedLink.parse(url) {
            tab = .scout
            if !usesScoutAnalyzeBeta {
                forceScoutAnalyze = true
            }
            analyze.openLink(seedLink)
            return
        }
        guard url.scheme?.lowercased() == DeepLink.scheme || url.fragment?.hasPrefix("q=") == true
                || URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?.contains(where: { $0.name == "q" }) == true
        else { return }
        guard !controller.isRunning else {
            showError("Stop the search before opening a shared search.", title: "Shared search"); return
        }
        do {
            query = try DeepLink.decode(url.absoluteString).loadedForBoard()
            controller.clearDisplayedResults()
            importNotice = "Loaded shared search"
            tab = .finder
        } catch { showError(AndroidCopy.linkError(error), title: "Shared search") }
    }

    func importClipboard(_ text: String) {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            showError("The clipboard has no text. Copy results JSON and try again."); return
        }
        importText(text, source: "clipboard")
    }

    func importFile(_ url: URL) {
        importResults(source: "file") {
            let access = url.startAccessingSecurityScopedResource()
            defer { if access { url.stopAccessingSecurityScopedResource() } }
            guard let handle = try? FileHandle(forReadingFrom: url) else {
                throw ResultsExportError("Could not read the selected file.")
            }
            defer { try? handle.close() }
            let limit = EngineInfo.shared.resultsFileMaxBytes + 1
            var data = Data()
            while data.count < limit {
                guard let chunk = try handle.read(upToCount: min(65_536, limit - data.count)), !chunk.isEmpty else { break }
                data.append(chunk)
            }
            return String(decoding: data, as: UTF8.self)
        }
    }

    func importText(_ text: String, source: String) {
        importResults(source: source) { text }
    }

    private func importResults(source: String, read: @escaping @Sendable () throws -> String) {
        guard !controller.isRunning else {
            showError("Stop the search before importing results."); return
        }
        Task {
          do {
            let imported = try await Task.detached {
                try ResultsExport.decode(read())
            }.value
            guard !controller.isRunning else {
                showError("Stop the search before importing results."); return
            }
            query = imported.query.loadedForBoard()
            // A copied search restores the query alone, as a shared link does.
            if imported.bareQuery {
                controller.clearDisplayedResults()
                importNotice = "Loaded search from \(source)"
                tab = .finder
                return
            }
            controller.loadImported(seeds: imported.seeds, dropped: imported.dropped,
                                    query: imported.query, trinkets: imported.trinkets)
            var notice = "Imported \(imported.seeds.count) seed\(imported.seeds.count == 1 ? "" : "s") from \(source)"
            if imported.dropped > 0 {
                notice += " · \(imported.dropped) duplicate or over-limit entr\(imported.dropped == 1 ? "y" : "ies") dropped"
            }
            if let version = imported.shpdVersion, version != EngineInfo.shared.shpdVersion {
                notice += " · made for Shattered Pixel Dungeon v\(version); this app targets v\(EngineInfo.shared.shpdVersion), so seeds may generate differently"
            }
            importNotice = notice
            showResults = true
            tab = .finder
          } catch { showError(AndroidCopy.importError(error, source: source)) }
        }
    }

    func export() {
        guard let query = controller.exportQuery, !controller.results.isEmpty else {
            showError("Run a search first — there are no results to export yet."); return
        }
        let text = ResultsExport.encode(query, seeds: controller.results.map(\.seed),
            appVersion: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "1.0",
            trinkets: controller.results.map(\.selectedTrinket))
        guard !text.isEmpty else { showError("This search could not be shared."); return }
        exportDocument = ResultsDocument(text: text)
    }

    func showError(_ message: String, title: String = "Results transfer") {
        alertTitle = title; alertMessage = message
    }

    private func isImageURL(_ url: URL) -> Bool {
        let ext = url.pathExtension.lowercased()
        return ["png", "jpg", "jpeg", "heic", "webp"].contains(ext)
    }

    private func openImageFile(_ url: URL) {
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        guard let data = try? Data(contentsOf: url), let image = UIImage(data: data) else {
            tab = .scout
            if !usesScoutAnalyzeBeta {
                forceScoutAnalyze = true
            }
            analyze.showScreenshotLoadError()
            return
        }
        openScreenshot(image)
    }
}
