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
        VStack(alignment: .leading, spacing: 16) {
            VStack(spacing: 0) {
                shortcut("Today’s daily run", icon: "calendar", value: DailyRunDate.code(), action: openToday)
                Divider().padding(.leading, 48)
                shortcut("Choose a date", icon: "calendar.badge.clock", action: chooseDate)
            }.fieldPanel()
            Button(action: openPhoto) {
                SettingsRow(symbol: "text.viewfinder", tint: AppTheme.accent, title: "Read a screenshot",
                            caption: "Choose a hero stats image from Photos")
            }.buttonStyle(.plain).fieldPanel()
            if let firstResult, let selectResult {
                shortcut("First Finder match", icon: "scope", value: firstResult.seed) {
                    selectResult(firstResult.seed)
                }.fieldPanel()
            }
        }
        .padding(.horizontal, 18).padding(.bottom, 20)
    }

    private func shortcut(_ title: String, icon: String, value: String? = nil,
                          action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: icon).foregroundStyle(AppTheme.accent).frame(width: 26)
                ViewThatFits(in: .horizontal) {
                    HStack { Text(title).fixedSize(); Spacer(); if let value { Text(value).foregroundStyle(.secondary).fixedSize() } }
                    VStack(alignment: .leading) { Text(title); if let value { Text(value).foregroundStyle(.secondary) } }
                }.frame(maxWidth: .infinity, alignment: .leading).font(.body)
                Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.tertiary)
            }.multilineTextAlignment(.leading).frame(minHeight: 48).contentShape(.rect)
        }.buttonStyle(.plain)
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
                        .frame(maxWidth: .infinity, minHeight: 28)
                }
                .buttonStyle(SeedActionStyle())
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
