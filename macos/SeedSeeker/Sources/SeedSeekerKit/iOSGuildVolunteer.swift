// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
import SwiftUI

struct iOSGuildVolunteer: View {
    let guild: GuildVolunteer
    let origin: String
    let blocked: Bool

    var body: some View {
        NetworkPanel {
            NetworkHeading("Seed Guild")
            GuildConfiguration(guild: guild)
            if origin != CommunityLobby.defaultOrigin {
                NetworkNote("Custom pool · \(origin)", warning: true)
            }
            if let error = guild.error { NetworkNote(error, warning: true) }
            NetworkAction("Volunteer for Seed Guild", "play.fill") {
                guild.start(origin: origin)
            }
            .disabled(blocked || !guild.canStart)
        }
    }
}

struct iOSGuildDashboard: View {
    let guild: GuildVolunteer
    let status: GuildStatus

    private var caption: String {
        guard status.state == .scheduled else { return "Seed Guild pool" }
        if let window = status.nextWindow { return "Resumes \(window) local" }
        return "Waiting for the next scheduled window"
    }

    var body: some View {
        VStack(spacing: 16) {
            NetworkStatusTitle(title: status.state.title, caption: caption)
            NetworkColumns {
                NetworkPanel {
                    NetworkHeading("Your contribution")
                    GuildMetrics(status: status)
                    Divider()
                    GuildWorkers(guild: guild)
                    if let error = guild.error { NetworkNote(error, warning: true) }
                }
            } right: {
                NetworkPanel {
                    GuildConfiguration(guild: guild)
                }
            }
            .padding(.horizontal, 18)
            Button(role: .destructive, action: guild.stop) {
                Label("Stop volunteering", systemImage: "stop.fill")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.bordered).controlSize(.large).tint(.red)
            .padding(.horizontal, 18)
        }
    }
}

private struct GuildConfiguration: View {
    let guild: GuildVolunteer
    @State private var expanded = false

    private var summary: String {
        let schedule = guild.schedule.isValid ? guild.schedule : guild.status?.schedule
        let window = schedule?.summary ?? "Incomplete schedule"
        if guild.isActive { return window }
        return "\(guild.workers) \(guild.workers == 1 ? "worker" : "workers") · \(window)"
    }

    var body: some View {
        Button { expanded.toggle() } label: {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 4) {
                    if guild.isActive {
                        NetworkHeading("Schedule").foregroundStyle(Color.primary)
                    } else {
                        Text("Configure").font(.subheadline.weight(.semibold)).foregroundStyle(IOSDesign.accent)
                    }
                    Text(summary).font(.subheadline.monospacedDigit())
                        .foregroundStyle(Color(uiColor: .secondaryLabel))
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 0)
                Image(systemName: expanded ? "chevron.up" : "chevron.down")
                    .font(.caption.bold()).foregroundStyle(IOSDesign.accent)
                    .accessibilityHidden(true)
            }
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel(guild.isActive ? "Schedule" : "Configure")
        .accessibilityValue("\(summary), \(expanded ? "Expanded" : "Collapsed")")
        if expanded {
            VStack(alignment: .leading, spacing: 12) {
                if !guild.isActive {
                    GuildWorkers(guild: guild)
                    Divider()
                }
                iOSVolunteerSchedule(guild: guild)
            }
            .padding(.top, 8)
        } else if let error = guild.schedule.validationError {
            NetworkNote(error, warning: true)
        }
    }
}

private struct GuildWorkers: View {
    let guild: GuildVolunteer

    var body: some View {
        Stepper(value: Binding(get: { guild.workers }, set: guild.setWorkers), in: 1...guild.maxWorkers) {
            VStack(alignment: .leading, spacing: 3) {
                Text("CPU workers").font(.subheadline.weight(.medium))
                Text("\(guild.workers) of \(guild.maxWorkers)")
                    .font(.subheadline.monospacedDigit()).foregroundStyle(IOSDesign.accent)
            }
        }
        .frame(minHeight: 44)
    }
}

private struct GuildMetrics: View {
    let status: GuildStatus

    var body: some View {
        let speed = status.rate.formatted(.number.precision(.fractionLength(0...1)))
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                metric("Seeds/s", speed, IOSDesign.accent)
                Spacer(minLength: 0)
                metric("Tested", status.tested.formatted(), .primary)
                Spacer(minLength: 0)
                metric("Volunteers", status.volunteers.formatted(), IOSDesign.accent)
            }
            VStack(alignment: .leading, spacing: 12) {
                metric("Seeds/s", speed, IOSDesign.accent)
                metric("Tested", status.tested.formatted(), .primary)
                metric("Volunteers", status.volunteers.formatted(), IOSDesign.accent)
            }
        }
        .monospacedDigit()
    }

    private func metric(_ title: String, _ value: String, _ tint: Color) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(value).font(.title3.bold()).foregroundStyle(tint).contentTransition(.numericText())
            Text(title).font(.caption).foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }
}
#endif
