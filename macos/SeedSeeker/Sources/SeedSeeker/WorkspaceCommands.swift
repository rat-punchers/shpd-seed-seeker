// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Menu items belong to the frontmost search window. A separate Environments
/// window never imports into, or copies a query from, a background workspace.
struct WorkspaceMenuActions {
    let select: (WorkspaceTab) -> Void
    let showGuide: () -> Void
    let openFile: (() -> Void)?
    let pasteFile: (() -> Void)?
    let exportFile: (() -> Void)?
    let copyLink: (() -> Void)?
    let copyJSON: (() -> Void)?
}

private struct WorkspaceActionsKey: FocusedValueKey {
    typealias Value = WorkspaceMenuActions
}

extension FocusedValues {
    var searchWorkspace: WorkspaceMenuActions? {
        get { self[WorkspaceActionsKey.self] }
        set { self[WorkspaceActionsKey.self] = newValue }
    }
}

extension ContentView {
    var menuActions: WorkspaceMenuActions {
        let available = workspaceTab == .finder && !controller.isRunning
        let canExport = available && controller.exportQuery != nil && !controller.results.isEmpty
        return WorkspaceMenuActions(
            select: { workspaceTab = $0 },
            showGuide: { showingShortcuts = true },
            openFile: available ? { showingImporter = true } : nil,
            pasteFile: available ? { importClipboard() } : nil,
            exportFile: canExport ? { beginExport() } : nil,
            copyLink: available ? { copyQueryLink() } : nil,
            copyJSON: available ? { copySearch() } : nil
        )
    }
}

struct WorkspaceCommands: Commands {
    @FocusedValue(\.searchWorkspace) private var workspace

    var body: some Commands {
        CommandGroup(after: .importExport) {
            Button("Import from File…") { workspace?.openFile?() }
                .keyboardShortcut("o")
                .disabled(workspace?.openFile == nil)
            Button("Import from Clipboard") { workspace?.pasteFile?() }
                .keyboardShortcut("o", modifiers: [.command, .shift])
                .disabled(workspace?.pasteFile == nil)
            Button("Export Results…") { workspace?.exportFile?() }
                .keyboardShortcut("e", modifiers: [.command, .shift])
                .disabled(workspace?.exportFile == nil)
        }
        CommandGroup(after: .pasteboard) {
            Divider()
            Button("Copy Search Link") { workspace?.copyLink?() }
                .keyboardShortcut("c", modifiers: [.command, .shift])
                .disabled(workspace?.copyLink == nil)
            Button("Copy Search as JSON") { workspace?.copyJSON?() }
                .disabled(workspace?.copyJSON == nil)
        }
        CommandGroup(after: .sidebar) {
            Button("Show Finder") { workspace?.select(.finder) }
                .keyboardShortcut("1")
                .disabled(workspace == nil)
            Button("Show Community") { workspace?.select(.community) }
                .keyboardShortcut("2")
                .disabled(workspace == nil)
        }
        CommandGroup(after: .help) {
            Button("Keyboard Shortcuts") { workspace?.showGuide() }
                .keyboardShortcut("/")
                .disabled(workspace == nil)
        }
    }
}

struct WorkspaceGuide: View {
    @Environment(\.dismiss) private var dismiss
    @State private var filter = ""
    @FocusState private var isFiltering: Bool

    struct Shortcut: Identifiable {
        let group: String
        let action: String
        let keys: String
        var id: String { action }

        init(_ group: String, _ action: String, _ keys: String) {
            self.group = group
            self.action = action
            self.keys = keys
        }
    }

    static let shortcuts: [Shortcut] = [
        Shortcut("Workspace", "Show Finder", "⌘1"),
        Shortcut("Workspace", "Show Community", "⌘2"),
        Shortcut("Workspace", "Keyboard shortcuts", "⌘/"),
        Shortcut("Search", "Enter a seed or date", "⌘L"),
        Shortcut("Search", "Start or cancel a search", "⌘↩"),
        Shortcut("Search", "Find an item in the editor", "⌘F"),
        Shortcut("Search", "Save the query as a preset", "⌘S"),
        Shortcut("Results", "Next or previous seed", "J / K"),
        Shortcut("Results", "Find loot, a source or a floor", "⌘F"),
        Shortcut("Results", "Show only matching items", "⇧⌘M"),
        Shortcut("Results", "Next or previous match", "⌘G / ⇧⌘G"),
        Shortcut("Results", "Copy selected seed", "⌘C"),
        Shortcut("Results", "Next or previous floor in the map", "J / K"),
        Shortcut("Environments", "Control in Environments", "⌘1"),
        Shortcut("Environments", "Help in Environments", "⌘2"),
        Shortcut("Environments", "Refresh controllers or public searches", "⌘R"),
        Shortcut("Map", "Zoom in or out", "+ / −"),
        Shortcut("Map", "Fit to window", "0"),
        Shortcut("Map", "Inspect items", "I"),
        Shortcut("Files and sharing", "Import from file", "⌘O"),
        Shortcut("Files and sharing", "Import from clipboard", "⇧⌘O"),
        Shortcut("Files and sharing", "Export results", "⇧⌘E"),
        Shortcut("Files and sharing", "Copy search link", "⇧⌘C"),
    ]

    static func matches(_ text: String) -> [Shortcut] {
        let words = text.split(whereSeparator: \.isWhitespace)
        return shortcuts.filter { shortcut in
            let row = [shortcut.group, shortcut.action, shortcut.keys].joined(separator: " ")
            return words.allSatisfy { row.localizedStandardContains(String($0)) }
        }
    }

    var body: some View {
        let matches = Self.matches(filter)
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Text("Keyboard Shortcuts").font(.system(size: 14, weight: .medium))
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
            }
            .padding(13)
            HStack {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField("Find an action or key", text: $filter)
                    .textFieldStyle(.plain).focused($isFiltering)
                if !filter.isEmpty {
                    Button { filter = ""; isFiltering = true } label: {
                        Image(systemName: "xmark.circle.fill")
                    }
                    .buttonStyle(.borderless).accessibilityLabel("Clear search")
                }
            }
            .padding(.horizontal, 6).frame(height: 23).insetPanel(radius: 5)
            .padding(.horizontal, 13).padding(.bottom, 10)
            Divider()
            if matches.isEmpty {
                ContentUnavailableView.search(text: filter)
            } else {
                List {
                    ForEach(["Workspace", "Search", "Results", "Files and sharing", "Environments", "Map"], id: \.self) { group in
                        let rows = matches.filter { $0.group == group }
                        if !rows.isEmpty {
                            Section(group) {
                                ForEach(rows) { row in
                                    LabeledContent {
                                        Text(row.keys).font(.body.monospacedDigit().weight(.medium))
                                            .padding(.horizontal, 8).padding(.vertical, 3)
                                            .background(.quaternary, in: .rect(cornerRadius: 5))
                                    } label: { Text(row.action) }
                                    .padding(.vertical, 2)
                                }
                            }
                        }
                    }
                }
                .listStyle(.inset)
            }
        }
        .frame(width: 460, height: 470)
        .background(Color.workspace)
        .onAppear { isFiltering = true }
    }
}
