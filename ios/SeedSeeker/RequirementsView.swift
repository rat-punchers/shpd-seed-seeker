// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UIKit

/// The board draws what the shared core's requirement board says — the folded
/// entries, every chip's words, what each chip may join — and every gesture
/// is one of its edits, named by row key: keys, rather than positions,
/// survive every rewrite.
struct RequirementsView: View {
    @Binding var query: SavedQuery
    let interaction: RequirementBoardInteraction
    @AppStorage("compactChips") var compactChips = false
    @Environment(\.accessibilityReduceMotion) var reduceMotion
    @Namespace var glass
    @GestureState var gestureActive = false
    @State var editor: RequirementsEditorPresentation?
    @State var resinEditor: RequirementsResinPresentation?
    @State var blanketsExpanded = false
    @State var blanketHelp = false
    @State var chipFrames: [String: CGRect] = [:]
    @State var boardFrame = CGRect.zero
    @State var hoverKey: Int64?
    @State var settling = false
    @State var liftGeneration = UUID()
    @State var suppressEditingUntil = Date.distantPast
    @State var stackKey: RequirementsStackPresentation?
    @State var landedKey: Int64?
    /// Why the last drop could not join, shown in the hint's place for a moment.
    @State var notice: String?
    @State var noticeReset: Task<Void, Never>?
    @AppStorage("learnedGrouping") var learnedGrouping = false
    @Namespace var sheetZoom

    var requirements: [ItemRequirement] { query.requirements }
    /// The shared core's board, memoized per change of the list, so drag
    /// frames and hover passes never ask the core again.
    var snapshot: RequirementBoard { query.board }
    var lift: RequirementLift? {
        get { interaction.lift }
        nonmutating set { interaction.lift = newValue }
    }

    var body: some View {
        GlassEffectContainer(spacing: 10) {
            VStack(alignment: .leading, spacing: 10) {
                board(blanket: false)
                if let notice {
                    Label(notice, systemImage: "exclamationmark.triangle").font(.footnote).foregroundStyle(AppTheme.curse)
                } else if let boardHint {
                    Text(boardHint).font(.footnote).foregroundStyle(.secondary)
                }
                Divider()
                HStack(spacing: 8) {
                    Button {
                        withAnimation(boardSpring) { blanketsExpanded.toggle() }
                    } label: {
                        HStack(spacing: 10) {
                            Image(systemName: "chevron.right")
                                .font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                                .rotationEffect(.degrees(blanketsExpanded ? 90 : 0))
                            Text("Blanket filters")
                            Spacer(minLength: 0)
                            if snapshot.blanketCount > 0 {
                                Text(snapshot.blanketCount.formatted())
                                    .monospacedDigit().foregroundStyle(AppTheme.accent)
                            }
                        }
                        .frame(maxWidth: .infinity, minHeight: 44)
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .background(frameReader(id: "blanket-disclosure"))
                    .accessibilityValue(blanketsExpanded ? "Expanded" : "Collapsed")
                    Button("About blanket requirements", systemImage: "info.circle") { blanketHelp = true }
                        .labelStyle(.iconOnly)
                        .frame(width: 44, height: 44)
                        .background(frameReader(id: "blanket-help"))
                }
                if blanketsExpanded {
                    Text("Match an existing item or resin donor.").font(.footnote).foregroundStyle(.secondary)
                    board(blanket: true)
                }
            }
        }
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: {
            boardFrame = $0
        }
        .onPreferenceChange(RequirementChipFrames.self) { chipFrames = $0 }
        .animation(boardSpring, value: requirements)
        .onChange(of: gestureActive) { _, active in
            if !active && lift != nil && !settling { returnLift() }
        }
        .onDisappear { resetLift() }
        .sheet(item: $editor) { presentation in
            RequirementsEditor(
                sheet: presentation.sheet,
                onPickResin: { picked in
                    // Arcane Resin has a sheet of its own; the picked draft
                    // moves there, with the wand chip it may replace.
                    editor = nil
                    Task { @MainActor in
                        try? await Task.sleep(for: .milliseconds(350))
                        resinEditor = RequirementsResinPresentation(sheet: picked, source: presentation.source)
                    }
                },
                onSave: { save($0) },
                onRemove: presentation.key.map { key in { remove(key: key) } }
            )
            .navigationTransition(.zoom(sourceID: presentation.source, in: sheetZoom))
        }
        .sheet(item: $resinEditor) { presentation in
            RequirementsResinEditor(sheet: presentation.sheet,
                                    onSave: { save($0) }, onRemove: removeResin)
                .navigationTransition(.zoom(sourceID: presentation.source, in: sheetZoom))
        }
        .sheet(item: $stackKey) { presentation in
            if let member = snapshot.chip(presentation.id) {
                RequirementsStackEditor(key: presentation.id, stack: member.stack,
                                        control: presentation.control) { edit in
                    editStack(presentation.id, edit)
                }
                .navigationTransition(.zoom(sourceID: presentation.source, in: sheetZoom))
            }
        }
        .sheet(isPresented: $blanketHelp) { BlanketGuide() }
    }

    /// Grouping is a gesture, so it is taught once, only when there are two
    /// chips to group, and never again after the first either/or group.
    var boardHint: String? {
        let shown = snapshot
        if shown.ordinaryCount == 0 && !query.arcaneResinAuto && query.arcaneResin == 0 {
            return "Choose an item to search for."
        }
        guard !learnedGrouping, shown.ordinaryCount >= 2,
              !shown.items.contains(where: { $0.cluster != nil }) else { return nil }
        return "Drag one item onto another to match either."
    }

    var boardSpring: Animation? {
        reduceMotion ? nil : .spring(response: 0.42, dampingFraction: 0.76)
    }

    func board(blanket: Bool) -> some View {
        RequirementsFlowLayout(spacing: compactChips ? 6 : 8) {
            ForEach(boardEntries(blanket: blanket)) { entry in
                boardEntry(entry.item)
                    .transition(.scale(scale: 0.8).combined(with: .opacity))
            }
            if !blanket, let resin = snapshot.resin {
                resinChip(resin)
            }
            Button {
                openEditor(RequirementSheet.open(rows: requirements, blanket: blanket, resin: query.boardResin,
                                                 offerResin: true),
                           key: nil, source: blanket ? "add-blanket" : "add")
            } label: {
                Label(blanket ? "Add blanket" : (snapshot.ordinaryCount == 0 ? "Add requirement" : "Add"), systemImage: "plus")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(AppTheme.accent)
                    .padding(.horizontal, 12)
                    .frame(minHeight: 44)
                    .background(AppTheme.accent.opacity(0.09), in: .capsule)
            }
            .buttonStyle(.plain)
            .matchedTransitionSource(id: blanket ? "add-blanket" : "add", in: sheetZoom)
            .background(frameReader(id: blanket ? "add-blanket" : "add"))
            .accessibilityLabel(blanket ? "Add blanket requirement" : "Add requirement")
            .opacity(interaction.isDragging ? 0.4 : 1)
            .disabled(interaction.isDragging)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}
