import SwiftUI
import SeedSeekerKit

/// The requirement sheet. Every control is drawn from the shared core's
/// form — whether it shows, what it offers, its bounds, its words and its
/// help text — and each move is one change sent to the core, whose answer is
/// the form drawn next. The sheet keeps what is its own: the two pages, the
/// glass, the title and buttons, and the headings of its pickers.
struct RequirementsEditor: View {
    @Environment(\.dismiss) private var dismiss
    /// Hands the sheet over to the resin sheet once Arcane Resin is picked.
    let onPickResin: (RequirementSheet) -> Void
    /// Saves the sheet onto the board; answers the sheet to keep showing
    /// when the core refused the save, its errors saying why.
    let onSave: (RequirementSheet) -> RequirementSheet?
    let onRemove: (() -> Void)?

    /// The sheet as the core last answered it.
    @State private var sheet: RequirementSheet
    @State private var details: Bool
    @State private var itemFilter = ""
    @Namespace private var editorGlass
    @Environment(\.accessibilityReduceMotion) var reduceMotion

    init(sheet: RequirementSheet,
         onPickResin: @escaping (RequirementSheet) -> Void,
         onSave: @escaping (RequirementSheet) -> RequirementSheet?,
         onRemove: (() -> Void)? = nil) {
        self.onPickResin = onPickResin
        self.onSave = onSave
        self.onRemove = onRemove
        _sheet = State(initialValue: sheet)
        _details = State(initialValue: sheet.form.mode == .edit)
    }

    var form: SheetForm { sheet.form }

    private var title: String {
        if form.blanket { return form.mode == .new ? "Add blanket requirement" : "Edit blanket requirement" }
        if form.mode == .new { return "Add requirement" }
        return form.inCluster ? "Edit alternative" : "Edit requirement"
    }

    var body: some View {
        NavigationStack {
            Group {
                if details {
                    detailsPage
                } else {
                    RequirementCatalog(sheet: $sheet, text: $itemFilter, pickResin: pickResin) { details = true }
                }
            }
            .safeAreaBar(edge: .bottom, spacing: 0) {
                if details || itemFilter.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { footer }
            }
            .scrollEdgeEffectStyle(.soft, for: .vertical)
            .background(AppTheme.background)
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } }
            }
        }
        .presentationDetents([.large])
        .presentationDragIndicator(.visible)
    }

    private var footer: some View {
        GlassEffectContainer(spacing: 18) {
            VStack(spacing: 12) {
                if details {
                    requirementPreview
                        .glassEffectID("preview", in: editorGlass)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                    HStack(spacing: 10) {
                        Button { showItemPage() } label: {
                            Label("Back", systemImage: "chevron.left")
                                .font(.subheadline.weight(.medium))
                                .frame(minWidth: 66, minHeight: 48)
                                .padding(.horizontal, 12)
                                .glassEffect(.regular.interactive(), in: .capsule)
                        }
                        .buttonStyle(.plain)
                        .glassEffectID("back", in: editorGlass)
                        if let onRemove {
                            Button(role: .destructive) { onRemove(); dismiss() } label: {
                                Image(systemName: "trash")
                                    .font(.system(size: 19, weight: .medium))
                                    .foregroundStyle(.red)
                                    .frame(width: 48, height: 48)
                                    .glassEffect(.regular.tint(.red.opacity(0.07)).interactive(), in: .circle)
                            }
                            .buttonStyle(.plain)
                            .tint(.red)
                            .accessibilityLabel(form.inCluster ? "Remove alternative" : "Remove requirement")
                            .glassEffectID("remove", in: editorGlass)
                        }
                        Spacer(minLength: 12)
                        primaryAction(form.mode == .new ? "Add" : "Save", symbol: "checkmark", action: save)
                            .disabled(!form.canSave)
                            .opacity(form.canSave ? 1 : 0.45)
                    }
                } else {
                    HStack(spacing: 12) {
                        if let item = form.item.selected {
                            Text(item.label)
                                .font(.subheadline.weight(.semibold))
                                .lineLimit(2)
                                .padding(.leading, 8)
                        }
                        Spacer(minLength: 0)
                        primaryAction("Next", symbol: "arrow.right") {
                            withAnimation(reduceMotion ? nil : .spring(response: 0.4, dampingFraction: 0.82)) { details = true }
                        }
                    }
                }
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, 12)
        .padding(.bottom, 10)
        .background(AppTheme.background)
    }

    /// The chip the save would put on the board, or why it cannot be saved.
    private var requirementPreview: some View {
        HStack(spacing: 12) {
            if let preview = form.preview {
                RequirementsChipSprite(face: preview.face, size: 36)
                VStack(alignment: .leading, spacing: 4) {
                    Text(preview.title).font(.subheadline.weight(.semibold))
                    if !preview.details.isEmpty {
                        Text(preview.details.joined(separator: " · "))
                            .font(.caption).foregroundStyle(.secondary)
                            .contentTransition(.numericText())
                    }
                }
                .animation(reduceMotion ? nil : .snappy, value: preview.details)
                .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                Text(form.errors.joined(separator: "\n"))
                    .font(.caption).foregroundStyle(.red).frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .padding(.horizontal, 17)
        .padding(.vertical, 14)
        .glassEffect(.regular, in: .rect(cornerRadius: 26))
    }

    private func primaryAction(_ title: String, symbol: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 9) {
                Text(title)
                Image(systemName: symbol).font(.subheadline.weight(.semibold))
            }
            .font(.headline)
            .foregroundStyle(AppTheme.background)
            .frame(minHeight: 52)
            .padding(.horizontal, 23)
            .glassEffect(.regular.tint(AppTheme.accent).interactive(), in: .capsule)
        }
        .buttonStyle(.plain)
        .glassEffectID("primary", in: editorGlass)
    }

    private func showItemPage() {
        withAnimation(reduceMotion ? nil : .spring(response: 0.4, dampingFraction: 0.82)) { details = false }
    }

    /// Arcane Resin is the query's own condition, edited on its own sheet:
    /// the picked resin goes there, with the chip it may replace.
    private func pickResin(_ source: RequirementSheet) {
        guard let picked = source.changing(.item(RequirementSheet.arcaneResin)), picked.form.resinPicked else { return }
        sheet = picked
        onPickResin(picked)
    }

    private func save() {
        guard saveDraft() else { return }
        dismiss()
    }

    private func saveDraft() -> Bool {
        guard let refused = onSave(sheet) else { return true }
        sheet = refused
        return false
    }

    // MARK: Changes

    /// Sends one change; the core's answer is the sheet shown next. A change
    /// the core cannot apply leaves the sheet as it was.
    func send(_ change: SheetChange) {
        if let next = sheet.changing(change) { sheet = next }
    }
}

/// A floor limit as the shared core offers it: its switch and, while it is
/// on, a slider over the floors it stops at, which skip the empty boss floors.
struct RequirementsFloorControl: View {
    let control: SheetFloorToggle
    @Binding var enabled: Bool
    @Binding var floor: Int

    private var position: Binding<Double> {
        Binding(get: { Double(control.index) }, set: { value in
            if let next = control.floor(at: Int(value.rounded())) { floor = next }
        })
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            Toggle(control.label, isOn: $enabled)
            if control.enabled {
                HStack {
                    Spacer()
                    Text(control.valueLabel).font(.subheadline).foregroundStyle(.tint)
                }
                RequirementGraduatedSlider(title: control.label, value: position,
                                           bounds: 0...Double(max(1, control.options.count - 1)))
                    .accessibilityValue(control.valueLabel)
            }
        }
    }
}
