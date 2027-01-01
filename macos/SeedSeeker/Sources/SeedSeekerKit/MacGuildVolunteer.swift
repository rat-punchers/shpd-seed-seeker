// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

struct MacGuildVolunteer: View {
    let guild: GuildVolunteer
    let origin: String
    let blocked: String?

    private var summary: String {
        let workers = guild.workers == 1 ? "1 worker" : "\(guild.workers) workers"
        let schedule = guild.schedule.isValid ? guild.schedule.summary : "Schedule incomplete"
        return "\(workers) · \(schedule)"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                DisclosureGroup {
                    GuildSettings(guild: guild).padding(.top, 10)
                } label: {
                    HStack(spacing: 10) {
                        NetworkHeading("Seed Guild", "person.3")
                        Text(summary).font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                            .lineLimit(1).help(summary)
                        Spacer(minLength: 0)
                    }
                }
                Button("Volunteer") { guild.start(origin: origin) }
                    .primaryActionStyle().fixedSize()
                    .disabled(blocked != nil || !guild.canStart)
            }
            if let error = guild.error { NetworkNotice(error) }
        }
        .padding(.horizontal, 12).padding(.vertical, 9)
        .insetPanel()
    }
}

struct MacGuildLive: View {
    let guild: GuildVolunteer
    let status: GuildStatus

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Seed Guild").font(.callout).foregroundStyle(.secondary)
                    NetworkHeading(status.state.title, status.state == .scheduled ? "clock" : "waveform")
                }
                Spacer()
                Button("Stop Volunteering", role: .destructive, action: guild.stop)
                    .tint(.red).fixedSize()
            }
            if status.state == .scheduled, let next = status.nextWindow {
                Text("Resumes \(next) local").monospacedDigit()
            }
            HStack(spacing: 6) {
                metric("Seeds/s", status.rate.formatted(.number.precision(.fractionLength(0...1))), .seedAccent)
                Divider()
                metric("Tested", status.tested.formatted())
                Divider()
                metric("Volunteers", status.volunteers.formatted())
            }
            .fixedSize(horizontal: false, vertical: true)
            .padding(.vertical, 3)
            if let error = guild.error { NetworkNotice(error) }
            Divider()
            GuildSettings(guild: guild)
        }
    }

    private func metric(_ title: String, _ value: String, _ color: Color = .primary) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(title).font(.callout).foregroundStyle(.secondary)
            Text(value).font(.system(size: 14, weight: .medium).monospacedDigit())
                .foregroundStyle(color).lineLimit(1).minimumScaleFactor(0.8).help(value)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}

private struct GuildSettings: View {
    let guild: GuildVolunteer

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack {
                Text("CPU workers")
                Spacer()
                Text("\(guild.workers) of \(guild.maxWorkers)").monospacedDigit()
                    .foregroundStyle(Color.seedAccent).fontWeight(.medium)
                Stepper("CPU workers", value: Binding(get: { guild.workers }, set: { guild.setWorkers($0) }),
                        in: 1...guild.maxWorkers)
                    .labelsHidden().accessibilityValue("\(guild.workers) of \(guild.maxWorkers)")
            }
            MacVolunteerSchedule(schedule: Binding(get: { guild.schedule }, set: { guild.setSchedule($0) }))
        }
    }
}
#endif
