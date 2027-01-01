import SeedSeekerKit
import SwiftUI
import UniformTypeIdentifiers

enum CopiedQuery { case link, search }

/// Plain-text JSON payload handed to `fileExporter`.
struct ResultsFileDocument: FileDocument {
    static let readableContentTypes: [UTType] = [.json]
    var text: String

    init(text: String) { self.text = text }
    init(configuration: ReadConfiguration) throws {
        text = String(data: configuration.file.regularFileContents ?? Data(), encoding: .utf8) ?? ""
    }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: Data(text.utf8))
    }
}

// MARK: - Helpers

/// Captures the NSWindow hosting a SwiftUI view, so the result-navigation key
/// monitor can scope itself to its own window in a multi-window WindowGroup.
struct WindowAccessor: NSViewRepresentable {
    @Binding var window: NSWindow?

    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        DispatchQueue.main.async { window = view.window }
        return view
    }

    func updateNSView(_ view: NSView, context: Context) {
        DispatchQueue.main.async { window = view.window }
    }
}
