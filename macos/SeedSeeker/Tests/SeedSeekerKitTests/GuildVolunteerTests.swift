// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import os
import Testing
@testable import SeedSeekerKit

@MainActor
@Suite("Guild volunteer and schedule")
struct GuildVolunteerTests {
    private func freshDefaults() -> UserDefaults {
        let suite = "dev.seedseeker.tests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defaults.removePersistentDomain(forName: suite)
        return defaults
    }

    @Test("Schedule canonicalizes, formats summary, and round-trips through UserDefaults")
    func schedulePersistenceAndSummary() {
        let defaults = freshDefaults()
        let raw = VolunteerSchedule(
            enabled: true,
            days: [.fri, .mon, .wed, .mon],
            start: "22:00",
            end: "06:00"
        )
        #expect(raw.isValid)
        #expect(raw.canonicalized().days == [.mon, .wed, .fri])
        #expect(raw.summary == "Mon, Wed, Fri · 22:00–06:00")

        VolunteerSchedulePersistence.save(raw, defaults: defaults)
        let loaded = VolunteerSchedulePersistence.load(defaults: defaults)
        #expect(loaded == raw.canonicalized())

        let weekdays = VolunteerSchedule(enabled: true, days: ScheduleDay.weekdays, start: "22:00", end: "06:00")
        #expect(weekdays.summary == "Mon–Fri · 22:00–06:00")
        let empty = VolunteerSchedule(enabled: true, days: [], start: "22:00", end: "06:00")
        #expect(!empty.isValid)
    }

    @Test("GuildVolunteer sends guildStart, live guildConfigure, and guildStop and blocks room helper")
    func guildLifecycleAndMutualExclusion() throws {
        let defaults = freshDefaults()
        let recorded = OSAllocatedUnfairLock<[String]>(initialState: [])
        let session = ClusterSession(deviceName: "Mac", defaults: defaults) { data in
            let object = (try? JSONSerialization.jsonObject(with: data) as? [String: Any]) ?? [:]
            let type = object["type"] as? String ?? ""
            recorded.withLock { $0.append(type) }
            let state: String
            let nextWindow: Any
            switch type {
            case "guildStart":
                state = "scheduled"
                nextWindow = "22:00"
            case "guildConfigure":
                state = "connecting"
                nextWindow = NSNull()
            case "guildStop":
                state = "idle"
                nextWindow = NSNull()
            default:
                state = "idle"
                nextWindow = NSNull()
            }
            let reply: [String: Any] = [
                "state": state,
                "origin": "https://seedseeker.nerdcoder.xyz",
                "workers": object["workers"] ?? 2,
                "volunteers": 4,
                "searches": 1,
                "tested": 0,
                "packets": 0,
                "rate": 0.0,
                "schedule": [
                    "enabled": type == "guildStart",
                    "days": ["mon", "tue", "wed", "thu", "fri"],
                    "start": "22:00",
                    "end": "06:00",
                ],
                "nextWindow": nextWindow,
                "error": NSNull(),
            ]
            return try JSONSerialization.data(withJSONObject: reply)
        }

        session.guild.setWorkers(2)
        session.guild.setSchedule(VolunteerSchedule(
            enabled: true,
            days: ScheduleDay.weekdays,
            start: "22:00",
            end: "06:00"
        ))
        session.guild.start()

        #expect(session.guild.isActive)
        #expect(session.guild.status?.state == .scheduled)
        #expect(session.guild.status?.nextWindow == "22:00")
        #expect(!session.canChangeRole)
        #expect(!session.helper.canQuickJoin)

        session.guild.setSchedule(VolunteerSchedule(
            enabled: false,
            days: ScheduleDay.weekdays,
            start: "22:00",
            end: "06:00"
        ))
        #expect(recorded.withLock { $0.last } == "guildConfigure")
        #expect(session.guild.status?.state == .connecting)

        session.guild.stop()
        #expect(!session.guild.isActive)
        #expect(session.canChangeRole)
    }
}
