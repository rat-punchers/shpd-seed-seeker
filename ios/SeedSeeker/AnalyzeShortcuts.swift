// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct AnalyzeShortcuts: View {
    let openToday: () -> Void
    let chooseDate: () -> Void
    let openPhoto: () -> Void
    let firstResult: SeedResult?
    let selectResult: ((String) -> Void)?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Quick start").font(.headline).accessibilityAddTraits(.isHeader)
            VStack(spacing: 0) {
                shortcut("Today’s daily run", subtitle: "Resets at midnight UTC", icon: "sunrise.fill",
                         tint: AppTheme.accent, action: openToday)
                Divider().padding(.leading, 72)
                shortcut("Choose a date", subtitle: "Browse daily runs", icon: "calendar",
                         tint: AppTheme.lavender, action: chooseDate)
                Divider().padding(.leading, 72)
                shortcut("Read a screenshot", subtitle: "Choose a hero stats image from Photos",
                         icon: "text.viewfinder", tint: AppTheme.teal, action: openPhoto)
            }
            .background(AppTheme.surface, in: .rect(cornerRadius: 22))
            if let firstResult, let selectResult {
                Text("From Finder").font(.headline).padding(.top, 8).accessibilityAddTraits(.isHeader)
                shortcut(firstResult.seed, subtitle: "Open your first match", icon: "scope",
                         tint: AppTheme.upgrade) {
                    selectResult(firstResult.seed)
                }
                .background(AppTheme.surface, in: .rect(cornerRadius: 22))
            }
        }
        .padding(.horizontal, 20)
        .padding(.bottom, 24)
    }

    private func shortcut(_ title: String, subtitle: String, icon: String, tint: Color,
                          action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 14) {
                Image(systemName: icon)
                    .font(.title3.weight(.semibold))
                    .foregroundStyle(tint)
                    .frame(width: 42, height: 42)
                    .background(tint.opacity(0.13), in: .rect(cornerRadius: 13))
                VStack(alignment: .leading, spacing: 4) {
                    Text(title).font(.body.weight(.medium))
                    Text(subtitle).font(.subheadline).foregroundStyle(.secondary)
                }
                .multilineTextAlignment(.leading)
                .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.secondary)
            }
            .padding(16)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}

struct DailyRunPicker: View {
    @Environment(\.dismiss) private var dismiss
    @State private var date = Date()
    let open: (String) -> Void

    var body: some View {
        NavigationStack {
            ScrollView {
                DatePicker("Daily run", selection: $date, displayedComponents: .date)
                    .datePickerStyle(.graphical)
                    .environment(\.calendar, DailyRunDate.calendar)
                    .environment(\.timeZone, DailyRunDate.calendar.timeZone)
                    .padding()
            }
            .safeAreaInset(edge: .bottom) {
                let code = DailyRunDate.code(date)
                Button {
                    dismiss()
                    open(code)
                } label: {
                    Text("Analyze \(code)").font(.headline)
                        .foregroundStyle(AppTheme.background)
                        .frame(maxWidth: .infinity, minHeight: 42)
                }
                .buttonStyle(.glassProminent)
                .disabled(!SeedCode.isScoutable(code))
                .padding()
            }
            .background(AppTheme.background)
            .navigationTitle("Daily run · UTC")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close") { dismiss() }
                }
            }
        }
        .presentationDetents([.fraction(0.7), .large])
    }
}
