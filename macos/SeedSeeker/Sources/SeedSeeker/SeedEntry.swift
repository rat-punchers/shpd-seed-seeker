// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct SeedEntry: View {
    @Bindable var model: ScoutViewModel
    let onScout: (String) -> Void
    var focusOnAppear = false
    @FocusState private var focused: Bool
    @State private var calendarVisible = false
    @State private var formatHelp = false

    static func randomCode() -> String {
        SeedCode.formatInput(String(decoding: (0..<9).map { _ in UInt8.random(in: 65...90) }, as: UTF8.self))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 7) {
                entry
                Button("Scout") { submit(model.input) }
                    .primaryActionStyle()
                    .help("Scout this seed")
                Divider().frame(height: 16)
                HStack(spacing: 6) {
                    todayButton
                    dateButton
                    randomButton
                }
                .buttonStyle(.borderless).navigationGroup()
            }
            if let error = model.error {
                Text(error).font(.callout).foregroundStyle(.red)
            } else if formatHelp {
                Text("Enter nine letters or a valid YYYY-MM-DD date.")
                    .font(.callout).foregroundStyle(.secondary)
            }
        }
        .disabled(model.loading)
        .background {
            if !focusOnAppear {
                Button("Enter seed") { focused = true }
                    .keyboardShortcut("l", modifiers: .command).hidden().frame(width: 0, height: 0)
            }
        }
        .onChange(of: model.loading) { if model.loading { focused = false } }
        .defaultFocus($focused, focusOnAppear)
        .onAppear { if focusOnAppear { focused = true } }
    }

    private var entry: some View {
        HStack(spacing: 5) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField("Seed or YYYY-MM-DD", text: $model.input)
                .textFieldStyle(.plain)
                .focused($focused)
                .accessibilityLabel("Seed code or daily date")
                .onChange(of: model.input) { _, value in
                    formatHelp = false
                    let formatted = SeedCode.formatInput(value)
                    if value != formatted { model.input = formatted }
                }
                .onSubmit { submit(model.input) }
                .help("Enter a seed or daily date (⌘L)")
            if model.loading {
                ProgressView().controlSize(.small)
            } else if !model.input.isEmpty {
                Button {
                    model.input = ""
                    model.error = nil
                    focused = true
                } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(.secondary) }
                    .buttonStyle(.plain).accessibilityLabel("Clear seed")
            }
        }
        .padding(.horizontal, 7)
        .frame(height: 23)
        .background(Color.panel, in: RoundedRectangle(cornerRadius: 5))
        .overlay(RoundedRectangle(cornerRadius: 5)
            .strokeBorder(focused ? Color.seedAccent : Color.hairline, lineWidth: focused ? 1.5 : 1))
    }

    private var todayButton: some View {
        Button("Today") { submit(DailyRunDate.code()) }
            .help("Scout today’s daily run (UTC)")
    }

    private var randomButton: some View {
        Button("Random seed", systemImage: "dice") { submit(Self.randomCode()) }
            .labelStyle(.iconOnly).help("Scout a random seed")
    }

    private var dateButton: some View {
        Button("Choose daily run date", systemImage: "calendar") { calendarVisible = true }
            .labelStyle(.iconOnly).help("Choose date")
        .popover(isPresented: $calendarVisible) {
            VStack(alignment: .leading, spacing: 12) {
                Label("Daily run", systemImage: "calendar").font(.body.weight(.medium))
                DatePicker("Daily date (UTC)", selection: Binding(
                    get: { DailyRunDate.date(model.input) ?? Date() },
                    set: { calendarVisible = false; submit(DailyRunDate.code($0)) }
                ), in: DailyRunDate.date("1970-01-01")!...DailyRunDate.date("9999-12-31")!, displayedComponents: .date)
                    .datePickerStyle(.graphical).labelsHidden()
                    .environment(\.calendar, DailyRunDate.calendar)
                    .environment(\.timeZone, DailyRunDate.calendar.timeZone)
                Divider()
                Button("Today · " + DailyRunDate.code() + " UTC") {
                    calendarVisible = false
                    submit(DailyRunDate.code())
                }.buttonStyle(.borderless)
            }.fixedSize().padding(16)
        }
    }

    private func submit(_ code: String) {
        guard !model.loading else { return }
        guard SeedCode.isScoutable(code) else { formatHelp = true; focused = true; return }
        formatHelp = false
        focused = false
        onScout(code)
    }
}
