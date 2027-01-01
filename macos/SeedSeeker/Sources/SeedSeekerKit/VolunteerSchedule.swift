// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

public enum ScheduleDay: String, CaseIterable, Codable, Hashable, Identifiable, Sendable {
    case mon, tue, wed, thu, fri, sat, sun

    public var id: String { rawValue }

    public var shortLabel: String {
        switch self {
        case .mon: "Mon"
        case .tue: "Tue"
        case .wed: "Wed"
        case .thu: "Thu"
        case .fri: "Fri"
        case .sat: "Sat"
        case .sun: "Sun"
        }
    }

    public var order: Int {
        switch self {
        case .mon: 0
        case .tue: 1
        case .wed: 2
        case .thu: 3
        case .fri: 4
        case .sat: 5
        case .sun: 6
        }
    }

    public static let weekdays: [ScheduleDay] = [.mon, .tue, .wed, .thu, .fri]
    public static let weekends: [ScheduleDay] = [.sat, .sun]
    public static let all: [ScheduleDay] = allCases
}

/// Recurring local-time window for Seed Guild volunteering.
public struct VolunteerSchedule: Codable, Equatable, Hashable, Sendable {
    public var enabled: Bool
    public var days: [ScheduleDay]
    public var start: String
    public var end: String

    public static let defaultSchedule = VolunteerSchedule(
        enabled: false,
        days: ScheduleDay.all,
        start: "22:00",
        end: "06:00"
    )

    public init(
        enabled: Bool = false,
        days: [ScheduleDay] = ScheduleDay.all,
        start: String = "22:00",
        end: String = "06:00"
    ) {
        self.enabled = enabled
        self.days = days
        self.start = start
        self.end = end
    }

    public var validationError: String? {
        guard Self.parseTimeMinutes(start) != nil else {
            return "Start time must be HH:MM (00:00–23:59)."
        }
        guard Self.parseTimeMinutes(end) != nil else {
            return "End time must be HH:MM (00:00–23:59)."
        }
        if enabled && canonicalDays.isEmpty {
            return "Select at least one day for the volunteer schedule."
        }
        return nil
    }

    public var isValid: Bool { validationError == nil }

    public var canonicalDays: [ScheduleDay] {
        let present = Set(days)
        return ScheduleDay.all.filter { present.contains($0) }
    }

    public func canonicalized() -> VolunteerSchedule {
        let startMin = Self.parseTimeMinutes(start) ?? 22 * 60
        let endMin = Self.parseTimeMinutes(end) ?? 6 * 60
        let sorted = canonicalDays
        return VolunteerSchedule(
            enabled: enabled && !sorted.isEmpty,
            days: sorted,
            start: Self.formatMinutes(startMin),
            end: Self.formatMinutes(endMin)
        )
    }

    public var summary: String {
        guard enabled else { return "Always on" }
        let sorted = canonicalDays
        let dayLabel: String
        if sorted.count == 7 { dayLabel = "Every day" }
        else if sorted == ScheduleDay.weekdays { dayLabel = "Mon–Fri" }
        else if sorted == ScheduleDay.weekends { dayLabel = "Sat–Sun" }
        else { dayLabel = sorted.map(\.shortLabel).joined(separator: ", ") }
        return start == end ? "\(dayLabel) · all day" : "\(dayLabel) · \(start)–\(end)"
    }

    public static func parseTimeMinutes(_ text: String) -> Int? {
        let parts = text.trimmingCharacters(in: .whitespacesAndNewlines).split(separator: ":")
        guard parts.count == 2, parts[0].count == 2, parts[1].count == 2,
              let hour = Int(parts[0]), let minute = Int(parts[1]),
              (0..<24).contains(hour), (0..<60).contains(minute) else { return nil }
        return hour * 60 + minute
    }

    public static func formatMinutes(_ minutes: Int) -> String {
        let normalized = ((minutes % 1440) + 1440) % 1440
        return String(format: "%02d:%02d", normalized / 60, normalized % 60)
    }

    public static func date(forHHMM text: String, calendar: Calendar = .current) -> Date {
        let mins = parseTimeMinutes(text) ?? 0
        var components = calendar.dateComponents([.year, .month, .day], from: Date())
        components.hour = mins / 60
        components.minute = mins % 60
        return calendar.date(from: components) ?? Date()
    }

    public static func hhmm(from date: Date, calendar: Calendar = .current) -> String {
        let components = calendar.dateComponents([.hour, .minute], from: date)
        return formatMinutes((components.hour ?? 0) * 60 + (components.minute ?? 0))
    }
}

public enum VolunteerSchedulePersistence {
    public static let defaultsKey = "volunteerSchedule"
    public static let workersDefaultsKey = "guildVolunteerWorkers"

    public static func load(defaults: UserDefaults = .standard) -> VolunteerSchedule {
        guard let data = defaults.data(forKey: defaultsKey),
              let decoded = try? JSONDecoder().decode(VolunteerSchedule.self, from: data) else {
            return .defaultSchedule
        }
        return decoded.canonicalized()
    }

    public static func save(_ schedule: VolunteerSchedule, defaults: UserDefaults = .standard) {
        guard let data = try? JSONEncoder().encode(schedule.canonicalized()) else { return }
        defaults.set(data, forKey: defaultsKey)
    }

    public static func loadWorkers(ceiling: Int, defaults: UserDefaults = .standard) -> Int {
        let maxCount = max(1, ceiling)
        let saved = defaults.integer(forKey: workersDefaultsKey)
        guard saved > 0 else { return max(1, min(maxCount, max(1, maxCount / 2))) }
        return min(maxCount, max(1, saved))
    }

    public static func saveWorkers(_ count: Int, ceiling: Int, defaults: UserDefaults = .standard) {
        defaults.set(min(max(1, ceiling), max(1, count)), forKey: workersDefaultsKey)
    }
}
