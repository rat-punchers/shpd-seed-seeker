// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UIKit

/// The "How many" sheet of an either/or cluster's member, whose stack is its
/// own. Every control is one board edit, applied as it is made, so the sheet
/// always shows the stack the board holds.
struct RequirementsStackEditor: View {
    @Environment(\.dismiss) private var dismiss
    /// The member, which the edits name.
    let key: Int64
    /// The member's stack as the board draws it now.
    let stack: BoardStack
    /// The stack section — the count's label and the copies' floor control —
    /// in the shared core's words.
    @State var control: SheetStack?
    /// Runs one edit; answers why the core refused it, and the stack
    /// section after it.
    let onEdit: (BoardEdit) -> (refusal: String?, control: SheetStack?)
    /// Why the core refused the last edit.
    @State private var refusal: String?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Label("Copies in this alternative", systemImage: "square.on.square")
                        .font(.headline).foregroundStyle(AppTheme.accent)
                    Stepper(value: countBinding, in: stack.countRange) {
                        HStack {
                            if let label = control?.label { Text(label) }
                            Spacer()
                            Text(stack.countText).foregroundStyle(.tint)
                        }
                    }
                } footer: {
                    if let refusal { Text(refusal).foregroundStyle(AppTheme.curse) }
                }.listRowBackground(AppTheme.surface)
                if stack.canSetCopyDepth, let copyFloor = control?.copyDepth {
                    Section {
                        RequirementsFloorControl(control: copyFloor, enabled: copyFloorEnabled(copyFloor),
                                                 floor: copyFloorValue(copyFloor))
                    }.listRowBackground(AppTheme.surface)
                }
            }
            .scrollContentBackground(.hidden)
            .background(AppTheme.background)
            .navigationTitle("How many")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
            }
        }
        .presentationDetents([.medium, .large])
    }

    private var countBinding: Binding<Int> {
        Binding(get: { stack.count }, set: { count in
            if count != stack.count { run(.setCount(key, count)) }
        })
    }

    /// Turning the limit on starts the copies at the floor the core offers.
    private func copyFloorEnabled(_ control: SheetFloorToggle) -> Binding<Bool> {
        Binding(get: { control.enabled }, set: { on in
            if on != control.enabled { run(.setCopyDepth(key, on ? control.value : nil)) }
        })
    }

    /// A slider stop the copies are not already at.
    private func copyFloorValue(_ control: SheetFloorToggle) -> Binding<Int> {
        Binding(get: { control.value }, set: { floor in
            if floor != control.value { run(.setCopyDepth(key, floor)) }
        })
    }

    private func run(_ edit: BoardEdit) {
        let answer = onEdit(edit)
        refusal = answer.refusal
        control = answer.control
    }
}
