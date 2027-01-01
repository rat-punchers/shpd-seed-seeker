// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
import Foundation
import SwiftUI

struct iOSVolunteerSchedule: View {
    let guild: GuildVolunteer
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .subheadline) private var dayWidth: CGFloat = 62

    private var schedule: Binding<VolunteerSchedule> {
        Binding(get: { guild.schedule }, set: guild.setSchedule)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Toggle("Limit to a schedule", isOn: schedule.enabled)
                .frame(minHeight: 44)
            if guild.schedule.enabled {
                presets
                LazyVGrid(columns: [GridItem(.adaptive(minimum: max(44, dayWidth)), spacing: 8)], spacing: 8) {
                    ForEach(ScheduleDay.all) { day in
                        dayButton(day)
                    }
                }
                if let error = guild.schedule.validationError {
                    NetworkNote(error, warning: true)
                    if guild.isActive {
                        Text("The previous schedule is still in effect.")
                            .font(.footnote).foregroundStyle(.secondary)
                    }
                }
                Divider()
                Text("Local time").font(.subheadline.weight(.semibold))
                clock("Start", value: schedule.start)
                clock("End", value: schedule.end)
                if guild.schedule.isOvernight {
                    Text("Overnight — ends next day").font(.footnote).foregroundStyle(.secondary)
                } else if guild.schedule.start == guild.schedule.end {
                    Text("All day").font(.footnote).foregroundStyle(.secondary)
                }
            }
        }
        .tint(IOSDesign.accent)
    }

    private var presets: some View {
        let layout = type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4))
            : AnyLayout(HStackLayout(spacing: 6))
        return layout {
            preset("Every day", days: ScheduleDay.all)
            preset("Weekdays", days: ScheduleDay.weekdays)
            preset("Weekends", days: ScheduleDay.weekends)
        }
    }

    private func preset(_ title: String, days: [ScheduleDay]) -> some View {
        Button {
            schedule.days.wrappedValue = days
        } label: {
            Text(title)
                .font(.subheadline.weight(.medium))
                .foregroundStyle(IOSDesign.accent)
                .frame(maxWidth: .infinity, minHeight: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func dayButton(_ day: ScheduleDay) -> some View {
        let selected = guild.schedule.days.contains(day)
        return Button {
            var days = guild.schedule.days
            if selected { days.removeAll { $0 == day } }
            else { days.append(day) }
            schedule.days.wrappedValue = days
        } label: {
            Text(day.shortLabel)
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(selected ? IOSDesign.onAccent : IOSDesign.accent)
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(selected ? IOSDesign.accent : IOSDesign.raised, in: .capsule)
                .overlay { Capsule().stroke(IOSDesign.separator, lineWidth: 0.5) }
                .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    // Use the same fixed zone for the picker and conversions so a daylight-saving
    // gap today can't shift a recurring local time.
    private static let clockCalendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .gmt
        return calendar
    }()

    private func clock(_ title: String, value: Binding<String>) -> some View {
        let calendar = Self.clockCalendar
        let date = Binding<Date>(
            get: { VolunteerSchedule.date(forHHMM: value.wrappedValue, calendar: calendar) },
            set: { value.wrappedValue = VolunteerSchedule.hhmm(from: $0, calendar: calendar) }
        )
        return DatePicker(title, selection: date, displayedComponents: .hourAndMinute)
            .datePickerStyle(.compact)
            .environment(\.calendar, calendar)
            .environment(\.timeZone, calendar.timeZone)
            .frame(minHeight: 44)
    }
}

private extension VolunteerSchedule {
    var isOvernight: Bool {
        guard let start = Self.parseTimeMinutes(start), let end = Self.parseTimeMinutes(end) else { return false }
        return start > end
    }
}
#endif
