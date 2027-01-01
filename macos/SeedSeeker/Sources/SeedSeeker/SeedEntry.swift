// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct SeedEntry: View {
    @Bindable var model: ScoutViewModel
    let onScout: (String) -> Void
    var featured = false
    @FocusState private var focused: Bool
    @State private var calendarVisible = false
    @State private var formatHelp = false

    static func randomCode() -> String {
        SeedCode.formatInput(String(decoding: (0..<9).map { _ in UInt8.random(in: 65...90) }, as: UTF8.self))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: featured ? 15 : 5) {
            HStack(spacing: 8) {
                entry
                if !featured {
                    dateButton
                    todayButton
                    randomButton
                }
            }
            if featured {
                HStack(spacing: 19) {
                    todayButton
                    dateButton
                    randomButton
                }
                .buttonStyle(.plain)
                .foregroundStyle(Color.white.opacity(0.94))
                .font(.body.weight(.medium))
            }
            if let error = model.error {
                Text(error).font(.callout).foregroundStyle(featured ? Color.white : .red)
            } else if formatHelp {
                Text("Enter nine letters or a valid YYYY-MM-DD date.")
                    .font(.callout).foregroundStyle(featured ? Color.white : .secondary)
            }
        }
        .disabled(model.loading)
        .background {
            Button("Enter seed") { focused = true }
                .keyboardShortcut("l", modifiers: .command).hidden().frame(width: 0, height: 0)
        }
        .onChange(of: model.loading) { if model.loading { focused = false } }
        .defaultFocus($focused, false)
    }

    private var entry: some View {
        HStack(spacing: 9) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField("Seed or YYYY-MM-DD", text: $model.input)
                .font(.system(size: featured ? 16 : 14, weight: .medium, design: .monospaced))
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
            Button { submit(model.input) } label: {
                HStack(spacing: 6) {
                    Text("Scout").fontWeight(.semibold)
                    if featured { Image(systemName: "arrow.right").font(.callout.bold()) }
                }
                .foregroundStyle(.white)
                .padding(.horizontal, featured ? 15 : 11).frame(height: featured ? 34 : 26)
                .background(Color.action, in: RoundedRectangle(cornerRadius: featured ? 9 : 7))
            }
            .buttonStyle(.plain)
            .help("Scout this seed")
        }
        .padding(.leading, 13).padding(.trailing, 5)
        .frame(height: featured ? 44 : 36)
        .background(Color.panel, in: RoundedRectangle(cornerRadius: featured ? 13 : 10))
        .overlay(RoundedRectangle(cornerRadius: featured ? 13 : 10)
            .strokeBorder(focused ? Color.iris : Color.hairline, lineWidth: focused ? 2 : 0.8))
        .environment(\.colorScheme, featured ? .light : colorScheme)
    }

    @Environment(\.colorScheme) private var colorScheme

    private var todayButton: some View {
        Button { submit(DailyRunDate.code()) } label: {
            if featured { Label("Today’s run", systemImage: "sun.max") } else { Text("Today") }
        }
        .help("Scout today’s daily run (UTC)")
    }

    private var randomButton: some View {
        Button { submit(Self.randomCode()) } label: {
            if featured { Label("Random", systemImage: "dice") } else { Image(systemName: "dice") }
        }.help("Scout a random seed").accessibilityLabel("Scout random seed")
    }

    private var dateButton: some View {
        Button { calendarVisible = true } label: {
            if featured { Label("Pick date", systemImage: "calendar") } else { Image(systemName: "calendar") }
        }
        .accessibilityLabel("Choose daily run date").help("Choose date")
        .popover(isPresented: $calendarVisible) {
            VStack(alignment: .leading, spacing: 12) {
                Label("Daily run", systemImage: "calendar").font(.headline)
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
                }.buttonStyle(.link)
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
