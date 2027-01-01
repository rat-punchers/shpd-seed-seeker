// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

struct MacVolunteerSchedule: View {
    @Binding var schedule: VolunteerSchedule

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            Toggle("Limit to a schedule", isOn: $schedule.enabled)
                .toggleStyle(.switch).controlSize(.small)
            if schedule.enabled {
                HStack(spacing: 6) {
                    Button("Every day") { schedule.days = ScheduleDay.all }
                    Button("Weekdays") { schedule.days = ScheduleDay.weekdays }
                    Button("Weekends") { schedule.days = ScheduleDay.weekends }
                }
                .controlSize(.small)
                HStack(spacing: 4) {
                    ForEach(ScheduleDay.all) { day in
                        let binding = selection(for: day)
                        let selected = binding.wrappedValue
                        Button { binding.wrappedValue.toggle() } label: {
                            Text(day.shortLabel)
                                .font(.callout.weight(.semibold))
                                .foregroundStyle(selected ? Color.onAccent : Color.primary)
                                .frame(minWidth: 25, minHeight: 24)
                                .padding(.horizontal, 6)
                                .background(selected ? Color.seedAccent : Color.panel, in: Capsule())
                                .overlay {
                                    if !selected { Capsule().strokeBorder(Color.hairline, lineWidth: 1) }
                                }
                                .contentShape(Capsule())
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(selected ? .isSelected : [])
                    }
                }
                HStack(spacing: 12) {
                    DatePicker("Start", selection: clock($schedule.start), displayedComponents: .hourAndMinute)
                    DatePicker("End", selection: clock($schedule.end), displayedComponents: .hourAndMinute)
                    Text("Local time").font(.callout).foregroundStyle(.secondary)
                }
                .datePickerStyle(.stepperField).controlSize(.small)
                .environment(\.timeZone, Self.clockCalendar.timeZone)
                if let error = schedule.validationError {
                    NetworkNotice(error)
                } else if isOvernight {
                    Text("Overnight — ends next day").font(.callout).foregroundStyle(.secondary)
                } else if schedule.start == schedule.end {
                    Text("All day on selected days").font(.callout).foregroundStyle(.secondary)
                }
            }
        }
    }

    private var isOvernight: Bool {
        guard let start = VolunteerSchedule.parseTimeMinutes(schedule.start),
              let end = VolunteerSchedule.parseTimeMinutes(schedule.end) else { return false }
        return start > end
    }

    private func selection(for day: ScheduleDay) -> Binding<Bool> {
        Binding(get: { schedule.days.contains(day) }, set: { selected in
            schedule.days = ScheduleDay.all.filter { $0 == day ? selected : schedule.days.contains($0) }
        })
    }

    // Use the same fixed zone for display and conversion so every local
    // wall-clock minute stays editable even when today's clock skips an hour.
    private static let clockCalendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .gmt
        return calendar
    }()

    private func clock(_ text: Binding<String>) -> Binding<Date> {
        let calendar = Self.clockCalendar
        return Binding(
            get: { VolunteerSchedule.date(forHHMM: text.wrappedValue, calendar: calendar) },
            set: { text.wrappedValue = VolunteerSchedule.hhmm(from: $0, calendar: calendar) }
        )
    }
}
#endif
