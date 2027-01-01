// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

struct MacController: View {
    let session: ClusterSession
    let status: ClusterControllerStatus
    let wide: Bool
    @State private var confirm = false
    @State private var copied = false

    var body: some View {
        NetworkCard {
            HStack {
                NetworkHeading(status.title, status.hosting ? "antenna.radiowaves.left.and.right" : "network")
                if !session.online { ProgressView().controlSize(.small) }
                Spacer()
                Button(status.hosting ? "Stop hosting" : "Disconnect", role: .destructive) {
                    session.refresh()
                    if session.controlsSearch { confirm = true } else { session.disconnect() }
                }
                .tint(.red)
                .confirmationDialog("Cancel the distributed search?", isPresented: $confirm, titleVisibility: .visible) {
                    Button(status.hosting ? "Stop hosting and cancel search" : "Disconnect and cancel search",
                           role: .destructive, action: session.disconnect)
                } message: { Text("This stops all workers on the current search.") }
            }
            if let origin = session.origin {
                HStack {
                    Text(verbatim: origin).font(.body.monospaced()).textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer()
                    Button(copied ? "Copied" : "Copy address", systemImage: copied ? "checkmark" : "doc.on.doc") {
                        NSPasteboard.general.clearContents()
                        copied = NSPasteboard.general.setString(origin, forType: .string)
                    }
                    .task(id: copied) {
                        guard copied else { return }
                        do { try await Task.sleep(for: .seconds(2)) } catch { return }
                        copied = false
                    }
                }
            }
            if status.waiting { NetworkNotice("Enable this Mac or a helper to continue.") }
            if let error = session.error { NetworkNotice(error) }
            if status.state != .connecting {
                SessionTotals(rate: status.liveRate, tested: status.tested, matches: status.matches)
                if !status.searching {
                    Text("Start a search in the main window. Local scans use the CPU and GPU settings in Search builder.")
                        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        if status.state != .connecting {
            NetworkCard {
                HStack {
                    NetworkHeading("This Mac", "desktopcomputer")
                    Spacer()
                    Toggle("Scan locally", isOn: Binding(get: { status.local }, set: session.setLocal))
                        .toggleStyle(.switch)
                }
                ClusterMetrics(rate: status.localRate, tested: status.localTested, matches: status.localMatches)
            }
            HStack {
                Text("Helpers").font(.title3.bold())
                Spacer()
                Text("\(status.onlineHelperCount) online  ·  \(status.peers.count) total")
                    .foregroundStyle(.secondary).monospacedDigit()
            }.padding(.horizontal, 4)
            if status.peers.isEmpty {
                NetworkCard {
                    NetworkHeading("Invite a helper", "plus.circle")
                    Text(status.hosting
                         ? "On another device, open Environments → Help. Choose this Mac from nearby controllers or enter its address."
                         : "Give your helpers the host address. Keep your private controller link to yourself.")
                        .fixedSize(horizontal: false, vertical: true)
                    Text("Only invite trusted devices. Helpers receive the search query and send matches back.")
                        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            } else {
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 16, alignment: .top), count: wide ? 2 : 1),
                          spacing: 16) {
                    ForEach(status.peers) { peer in
                        NetworkCard { ClusterPeerSection(session: session, peer: peer) }
                    }
                }
            }
        }
    }
}

struct MacHelping: View {
    let helper: ClusterHelper
    let status: ClusterStatus

    var body: some View {
        NetworkBanner(title: status.state.title, subtitle: helper.activeTitle ?? "Sharing this Mac’s CPU with another device.")
        NetworkCard {
            HStack {
                NetworkHeading("Your contribution", "chart.bar.fill")
                if [.connecting, .reconnecting].contains(status.state) {
                    ProgressView().controlSize(.small)
                }
                Spacer()
                Button("Stop helping", systemImage: "stop.fill", role: .destructive, action: helper.stop).tint(.red)
            }
            SessionTotals(rate: status.rate, tested: status.tested, matches: status.matches)
            if let error = helper.error { NetworkNotice(error) }
        }
        NetworkCard {
            NetworkHeading(status.name, "desktopcomputer")
            if let host = helper.host {
                LabeledContent("Host") {
                    Text(verbatim: host).font(.callout.monospaced()).textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Divider()
            LabeledContent("Active workers", value: "\(status.active) of \(status.workers)")
            ProgressView(value: Double(status.active), total: Double(max(status.workers, 1)))
                .accessibilityLabel("Active workers")
            LabeledContent("Worker limit", value: status.capacity.formatted())
            Text("Helping continues while Seed Seeker is open. Stop helping to change your worker limit or join a different search.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct SessionTotals: View {
    let rate: Double
    let tested, matches: UInt64

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                number("Seeds / sec", rate.formatted(.number.precision(.fractionLength(0...1))), .iris)
                Divider()
                number("Tested", tested.formatted(), .primary)
                Divider()
                number("Matches", matches.formatted(), .shatteredMint)
            }
            ClusterMetrics(rate: rate, tested: tested, matches: matches)
        }
        .padding(14).background(Color.inspector, in: RoundedRectangle(cornerRadius: 10))
    }

    private func number(_ title: String, _ value: String, _ color: Color) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(title).font(.callout).foregroundStyle(.secondary)
            Text(value).font(.title.bold().monospacedDigit()).foregroundStyle(color)
        }
        .fixedSize().frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}
#endif
