// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

private struct EditorSession: Identifiable {
    let id = UUID()
    let sheet: RequirementSheet
}

struct QueryView: View {
    @Binding var query: SavedQuery
    let userPresets: [QueryPreset]
    let onApplyPreset: (QueryPreset) -> Void
    let onSavePreset: (String) -> Void
    let onDeletePreset: (QueryPreset) -> Void
    let controller: SearchController
    let onStart: () -> Void
    let canUndo: Bool
    let undo: () -> Void
    @AppStorage(WorkerPersistence.defaultsKey) private var workerCount = WorkerPersistence.unset
    @State private var editor: EditorSession?
    @State private var showingSavePreset = false
    @State private var presetName = ""
    @State private var blanketsExpanded = false
    @State private var showingBlanketHelp = false
    @State private var analyzedDocument: Data?
    @State private var analysis: QueryAnalysis?
    @State private var pendingDeletion: QueryPreset?

    private var board: RequirementBoard { query.board }
    private var itemCount: Int { board.ordinaryCount + (query.boardResin == nil ? 0 : 1) }
    private var empty: Bool { itemCount == 0 && query.floorRequirements.isEmpty && board.blanketCount == 0 }
    private var workers: Int { WorkerPersistence.resolve(saved: workerCount, ceiling: EngineInfo.availableWorkers) }

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 19) {
                    heading
                    requirements
                    blanketBoard
                    Divider()
                    SearchOptions(query: $query, controller: controller, workerCount: $workerCount)
                }
                .padding(21)
            }
            Divider()
            searchAction
        }
        .background(Color.inspector)
        .sheet(item: $editor) { session in
            RequirementEditor(sheet: session.sheet, onCancel: { editor = nil }, onSave: save)
        }
        .alert("Save Preset", isPresented: $showingSavePreset) {
            TextField("Preset name", text: $presetName)
            Button("Cancel", role: .cancel) {}
            Button("Save") { onSavePreset(presetName) }
                .disabled(presetName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        } message: {
            Text("Save the current requirements and search settings. An existing preset with this name will be replaced.")
        }
        .alert("Delete preset?", isPresented: Binding(get: { pendingDeletion != nil },
            set: { if !$0 { pendingDeletion = nil } }), presenting: pendingDeletion) { preset in
                Button("Delete", role: .destructive) { onDeletePreset(preset) }
                Button("Cancel", role: .cancel) {}
            } message: { Text($0.name) }
    }

    private var heading: some View {
        HStack(spacing: 10) {
            Text("Search builder").font(.system(size: 22, weight: .bold))
            Spacer()
            if canUndo {
                Button(action: undo) { Image(systemName: "arrow.uturn.backward") }
                    .buttonStyle(.borderless)
                    .help("Restore the query before the last load")
                    .accessibilityLabel("Restore previous query")
            }
            Menu {
                Button("Save Current Query…", systemImage: "bookmark.badge.plus") {
                    presetName = ""
                    showingSavePreset = true
                }.keyboardShortcut("s")
                if !userPresets.isEmpty {
                    Section("Saved") {
                        ForEach(userPresets) { preset in
                            Button(preset.name) { onApplyPreset(preset) }
                        }
                    }
                    Menu("Delete Saved Preset", systemImage: "trash") {
                        ForEach(userPresets) { preset in
                            Button(preset.name, role: .destructive) { pendingDeletion = preset }
                        }
                    }
                }
                Section("Included") {
                    ForEach(BuiltInPresets.all) { preset in
                        Button(preset.name) { onApplyPreset(preset) }
                    }
                }
            } label: { Label("Presets", systemImage: "bookmark") }
            .fixedSize()
        }
    }

    private var requirements: some View {
        VStack(alignment: .leading, spacing: 11) {
            HStack {
                Text("Requirements").font(.headline)
                if itemCount > 0 { CountBadge(itemCount) }
                Spacer()
                if itemCount > 1 {
                    Text("Drag together for either/or").font(.caption).foregroundStyle(.secondary)
                }
            }
            if itemCount == 0 {
                CategoryGrid { category in addRequirement(category: category) }
                    .background {
                        Button("Add Requirement") { addRequirement() }
                            .keyboardShortcut("n").hidden().frame(width: 0, height: 0)
                    }
            } else {
                chips(blanket: false)
            }
        }
    }

    private func chips(blanket: Bool) -> some View {
        RequirementBoardView(board: board, blanket: blanket, arcaneResin: $query.arcaneResin,
                             arcaneResinFilter: $query.arcaneResinFilter, arcaneResinAuto: $query.arcaneResinAuto,
                             onOpen: { showEditor(RequirementSheet.open(rows: query.requirements, key: $0, resin: query.boardResin)) },
                             onEditResin: { showEditor(RequirementSheet.open(rows: query.requirements, resin: query.boardResin, openResin: true)) },
                             onAdd: { addRequirement(blanket: blanket) },
                             perform: { edits in
                                 let result = RequirementBoard.apply(edits, to: query.requirements, resin: query.boardResin)
                                 if let result, result.changed { query.requirements = result.rows }
                                 return result?.refusal
                             })
    }

    private var blanketBoard: some View {
        DisclosureGroup(isExpanded: $blanketsExpanded) {
            chips(blanket: true).padding(.top, 8)
        } label: {
            HStack(spacing: 7) {
                Text("Blanket requirements").font(.body.weight(.medium))
                if board.blanketCount > 0 { CountBadge(board.blanketCount) }
                Button { showingBlanketHelp.toggle() } label: { Image(systemName: "info.circle") }
                    .buttonStyle(.plain).foregroundStyle(.secondary)
                    .help("About blanket requirements")
                    .accessibilityLabel("About blanket requirements")
                    .popover(isPresented: $showingBlanketHelp) {
                        Text("Each blanket must match one item already fulfilling a requirement or contributing Arcane Resin. All filters in a blanket apply to the same item. Separate blankets can match the same or different items.\n\nFor example, require Lightning, Disintegration and Frost at +2 or higher, then add an Any wand blanket at exactly +3 from the Wandmaker.")
                            .frame(width: 320).padding()
                    }
            }
        }
    }

    private var requestError: String? {
        guard !empty else { return nil }
        do { _ = try query.searchRequest() }
        catch let failure as ModelValidationError {
            switch failure {
            case .arcaneResin, .maximumDepth, .challenges, .floorRequirements:
                return failure.errorDescription
            case .emptyRequirements where query.requirements.isEmpty:
                return failure.errorDescription
            default: return board.problems.first?.message ?? failure.errorDescription
            }
        } catch { return error.localizedDescription }
        return board.problems.first?.message
    }

    private var searchAction: some View {
        let request = try? query.searchRequest()
        let document = request.flatMap { try? QueryDocument.encode($0) }
        let impossible = analyzedDocument == document && analysis?.impossible == true
        let running = controller.isRunning
        return VStack(alignment: .leading, spacing: 10) {
            if let blocked = controller.startBlockedMessage {
                Label(blocked, systemImage: "network").font(.caption).foregroundStyle(.secondary)
            }
            if let requestError {
                Label(requestError, systemImage: "exclamationmark.triangle")
                    .font(.callout).foregroundStyle(Color.shatteredYellow)
            } else if let document {
                QueryEstimateView(document: document) { document, result in
                    analyzedDocument = document
                    analysis = result
                }
            } else if !running {
                Text("Choose an item or a preset to start a search.")
                    .font(.callout).foregroundStyle(.secondary)
            }
            Button {
                if running {
                    controller.cancel()
                } else if empty {
                    addRequirement()
                } else if let request, let document, board.problems.isEmpty,
                          (try? QueryAnalysis.impossibilityReason(document)) == nil {
                    onStart()
                    controller.start(request, workers: workers)
                }
            } label: {
                HStack {
                    Label(running ? "Cancel Search" : empty ? "Add Requirement" : "Start Search",
                          systemImage: running ? "stop.fill" : empty ? "plus" : "play.fill")
                    Spacer()
                    Text("⌘ ↩").font(.callout).opacity(0.82).accessibilityHidden(true)
                }.font(.headline).padding(.horizontal, 6).frame(height: 30)
            }
            .buttonStyle(.borderedProminent)
            .tint(running ? .red : Color.action)
            .disabled(!running && !empty && (!controller.canStart || document == nil || impossible || !board.problems.isEmpty))
            .keyboardShortcut(.return, modifiers: .command)
        }
        .padding(.horizontal, 21).padding(.vertical, 16)
    }

    private func addRequirement(blanket: Bool = false, category: ItemCategory? = nil) {
        guard let opened = RequirementSheet.open(rows: query.requirements, blanket: blanket,
                                                 resin: query.boardResin, offerResin: !blanket) else { return }
        showEditor(category.flatMap { opened.changing(.category($0.rawValue)) } ?? opened)
    }

    private func showEditor(_ sheet: RequirementSheet?) {
        if let sheet { editor = EditorSession(sheet: sheet) }
    }

    private func save(_ sheet: RequirementSheet) -> RequirementSheet? {
        guard let outcome = sheet.save(onto: query.requirements) else { return sheet }
        switch outcome {
        case .refused(let refused):
            return refused
        case .saved(let saved):
            if saved.changed { query.requirements = saved.rows }
            switch saved.resin {
            case .set(let condition):
                query.arcaneResinAuto = condition.auto
                query.arcaneResin = condition.amount
                query.arcaneResinFilter = condition.filter
            case .clear:
                query.arcaneResin = 0
                query.arcaneResinAuto = false
                query.arcaneResinFilter = .init()
            case .unchanged:
                break
            }
            editor = nil
            return nil
        }
    }
}
