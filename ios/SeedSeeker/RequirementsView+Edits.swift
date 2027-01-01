// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UIKit

extension RequirementsView {
    func tag(_ text: String, upgrade: Bool = false) -> some View {
        let color = upgrade ? AppTheme.upgrade : AppTheme.seed
        return Text(text).font(.caption2.monospaced().weight(upgrade ? .bold : .semibold))
            .foregroundStyle(color).padding(.horizontal, 5).padding(.vertical, 2)
            .background(color.opacity(upgrade ? 0.12 : 0.14), in: Capsule())
    }

    /// Uncursed is a green checkmark in the same capsule as the text tags.
    var uncursedTag: some View {
        Text(Image(systemName: "checkmark")).font(.caption2.weight(.bold))
            .foregroundStyle(AppTheme.softGreen).padding(.horizontal, 5).padding(.vertical, 2)
            .background(AppTheme.softGreen.opacity(0.14), in: Capsule())
            .accessibilityLabel("Uncursed")
    }

    /// Opens a cluster member's "How many" sheet on its `key`.
    func showStack(_ key: Int64, source: String) {
        stackKey = RequirementsStackPresentation(id: key, source: source,
                                                 control: stackControl(of: key, in: requirements))
    }

    /// Runs one edit of a member's "How many" sheet on the board as it is
    /// made, and answers what the sheet shows next: why the core refused it,
    /// and the stack section's words and copy floor after it.
    func editStack(_ key: Int64, _ edit: BoardEdit) -> (refusal: String?, control: SheetStack?) {
        let result = apply([edit])
        if result?.refusal != nil { UINotificationFeedbackGenerator().notificationOccurred(.warning) }
        return (result?.refusal?.message, stackControl(of: key, in: result?.rows ?? requirements))
    }

    /// The stack section as the shared core words it for the member's own
    /// sheet: the count's label, and the copies' floor control — its switch,
    /// the floors it stops at and the floor it turns on at.
    func stackControl(of key: Int64, in rows: [ItemRequirement]) -> SheetStack? {
        RequirementSheet.open(rows: rows, key: key)?.form.stack
    }

    /// Shows a sheet the shared core opened as the chip or "Add" was tapped,
    /// never from the sheet's own builder, which runs again on every update.
    func openEditor(_ sheet: RequirementSheet?, key: Int64?, source: String) {
        guard let sheet else { return }
        editor = RequirementsEditorPresentation(sheet: sheet, key: key, source: source)
    }

    /// Saves a sheet onto the list as it is now, through the shared core:
    /// the rows it writes back — only when they changed — and the query's
    /// resin when the sheet set or cleared it. Answers the sheet to keep
    /// showing when the core refused the save; its errors say why.
    func save(_ sheet: RequirementSheet) -> RequirementSheet? {
        guard let outcome = sheet.save(onto: requirements) else { return sheet }
        switch outcome {
        case .refused(let refused):
            return refused
        case .saved(let saved):
            withAnimation(boardSpring) {
                if saved.changed { query.requirements = saved.rows }
                switch saved.resin {
                case .set(let condition):
                    query.arcaneResin = condition.amount
                    query.arcaneResinAuto = condition.auto
                    query.arcaneResinFilter = condition.filter
                case .clear:
                    query.arcaneResin = 0
                    query.arcaneResinAuto = false
                    query.arcaneResinFilter = ArcaneResinFilter()
                case .unchanged:
                    break
                }
            }
            // Keys the core had to repair carry the chip the board is
            // following along with them.
            if saved.changed { landedKey = landedKey.map { saved.key(following: $0) } }
            if sheet.form.mode == .new { land(saved.focus) }
            return nil
        }
    }

    /// A new chip lands lit: its glass takes on the accent as the editor
    /// folds away, then cools to the board's own tint.
    func land(_ key: Int64?) {
        guard let key else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(reduceMotion ? 0 : 280))
            withAnimation(boardSpring) { landedKey = key }
            try? await Task.sleep(for: .milliseconds(900))
            guard landedKey == key else { return }
            withAnimation(reduceMotion ? nil : .easeOut(duration: 0.8)) { landedKey = nil }
        }
    }

    /// Runs board edits through the shared core, writing the rows back only
    /// when they changed: an edit that did nothing leaves the query — and
    /// the search it would resume or refine — untouched.
    @discardableResult
    func apply(_ edits: [BoardEdit]) -> RequirementBoard? {
        guard let result = RequirementBoard.apply(edits, to: requirements, resin: query.boardResin) else { return nil }
        if result.changed {
            withAnimation(boardSpring) { query.requirements = result.rows }
            // Keys the core had to repair carry the chip the board is
            // following along with them.
            landedKey = landedKey.map { result.key(following: $0) }
        }
        return result
    }

    func join(key: Int64, target: Int64) {
        if let refusal = apply([.join(source: key, target: target)])?.refusal { show(refusal.message) }
    }

    /// Takes one item of a member out on its own; the core may refuse it
    /// when every group label is in use.
    func detach(key: Int64) {
        warn(apply([.detach(key)])?.refusal)
    }

    /// Removes the chip with its whole stack: its sheet's and VoiceOver's
    /// Remove.
    func remove(key: Int64) {
        apply([.remove(key)])
    }

    /// Removes one item of the chip: what the remove target takes, since a
    /// drag moves one item.
    func removeOne(key: Int64) {
        warn(apply([.removeOne(key)])?.refusal)
    }

    /// Says why the core refused an edit, with a warning haptic.
    func warn(_ refusal: BoardRefusal?) {
        guard let refusal else { return }
        UINotificationFeedbackGenerator().notificationOccurred(.warning)
        show(refusal.message)
    }

    /// Says why a drop could not join, in the hint's place, for a moment.
    func show(_ message: String) {
        withAnimation(boardSpring) { notice = message }
        noticeReset?.cancel()
        noticeReset = Task { @MainActor in
            try? await Task.sleep(for: .seconds(3))
            guard !Task.isCancelled else { return }
            withAnimation(boardSpring) { notice = nil }
        }
    }

    func removeResin() {
        withAnimation(boardSpring) {
            query.arcaneResin = 0
            query.arcaneResinAuto = false
            query.arcaneResinFilter = ArcaneResinFilter()
        }
    }
}
