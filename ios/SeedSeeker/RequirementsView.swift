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
          VStack(alignment: .leading, spacing: 18) {
            board(blanket: false)
            if let notice {
                Label(notice, systemImage: "exclamationmark.triangle")
                    .font(.footnote)
                    .foregroundStyle(.orange)
                    .padding(.top, -8)
                    .transition(.opacity.combined(with: .move(edge: .top)))
            } else if let boardHint {
                Label(boardHint.text, systemImage: boardHint.symbol)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .padding(.top, -8)
                    .transition(.opacity.combined(with: .move(edge: .top)))
            }
            VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Button {
                    withAnimation(boardSpring) { blanketsExpanded.toggle() }
                } label: {
                    HStack(spacing: 9) {
                        Image(systemName: "square.3.layers.3d")
                            .font(.subheadline)
                        Text("Blanket filters")
                        Text(snapshot.blanketCount.formatted())
                            .font(.caption.bold()).foregroundStyle(AppTheme.lavender)
                            .padding(.horizontal, 7).padding(.vertical, 3)
                            .background(AppTheme.lavender.opacity(0.15), in: .capsule)
                        Image(systemName: blanketsExpanded ? "chevron.up" : "chevron.down")
                            .font(.caption2.weight(.semibold))
                    }
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(Color.primary.opacity(blanketsExpanded ? 1 : 0.85))
                    .padding(.horizontal, 15)
                    .frame(minHeight: 46)
                    .glassEffect(.regular.interactive(), in: .capsule)
                    .glassEffectID("blanket-disclosure", in: glass)
                }
                .buttonStyle(.plain)
                .background(frameReader(id: "blanket-disclosure"))
                .accessibilityHint(blanketsExpanded ? "Collapse blankets" : "Expand blankets")
                Button { blanketHelp = true } label: {
                    Image(systemName: "info")
                        .font(.subheadline.weight(.medium))
                        .foregroundStyle(.secondary)
                        .frame(width: 46, height: 46)
                        .glassEffect(.regular.interactive(), in: .circle)
                        .glassEffectID("blanket-help", in: glass)
                }
                .buttonStyle(.plain)
                .background(frameReader(id: "blanket-help"))
                .accessibilityLabel("About blanket requirements")
            }
            if blanketsExpanded {
                Text("Match an existing item or resin donor.").font(.footnote).foregroundStyle(.secondary)
                    .padding(.vertical, 6)
                board(blanket: true)
            }
            }
            .padding(.bottom, blanketsExpanded ? 16 : 0)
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
    var boardHint: (text: String, symbol: String)? {
        let shown = snapshot
        if shown.ordinaryCount == 0 && !query.arcaneResinAuto && query.arcaneResin == 0 {
            return ("Add the items a seed must contain.", "sparkles")
        }
        guard !learnedGrouping, shown.ordinaryCount >= 2,
              !shown.items.contains(where: { $0.cluster != nil }) else { return nil }
        return ("Hold a chip and drop it on another for either/or.", "hand.draw")
    }

    var boardSpring: Animation? {
        reduceMotion ? nil : .spring(response: 0.42, dampingFraction: 0.76)
    }

    func board(blanket: Bool) -> some View {
        RequirementsFlowLayout(spacing: compactChips ? 10 : 12) {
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
                Label(blanket ? "Add blanket" : "Add", systemImage: "plus")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(AppTheme.accent)
                    .padding(.horizontal, 20)
                    .frame(minHeight: compactChips ? 46 : 54)
                    .glassEffect(.regular.tint(AppTheme.accent.opacity(0.08)).interactive(), in: .capsule)
                    .glassEffectID(blanket ? "add-blanket" : "add", in: glass)
            }
            .buttonStyle(.plain)
            .matchedTransitionSource(id: blanket ? "add-blanket" : "add", in: sheetZoom)
            .background(frameReader(id: blanket ? "add-blanket" : "add"))
            .accessibilityLabel(blanket ? "Add blanket requirement" : "Add requirement")
            .opacity(interaction.isDragging ? 0.4 : 1)
            .disabled(interaction.isDragging)
        }
        .padding(.vertical, blanket ? 0 : 8)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}
