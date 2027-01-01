// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// Keep every floor available, even when a match is buried deep in the run.
struct FloorIndex: View {
    let world: ScoutWorld
    let depths: [Int]
    let matches: Set<Int>
    let matched: Int
    let total: Int
    let jump: (Int) -> Void

    var body: some View {
        let marked = Set(matches.compactMap { world.items.indices.contains($0) ? world.items[$0].depth : nil })
        HStack(spacing: 12) {
            Text("\(world.items.count) items · \(depths.count) floors")
                .font(.callout).foregroundStyle(.secondary)
            if total > 0 {
                Label("\(matched) of \(total) matched", systemImage: "checkmark.circle")
                    .font(.callout.weight(.medium))
                    .foregroundStyle(matched == 0 ? Color.secondary : Color.shatteredMint)
            }
            Spacer(minLength: 0)
            Menu("Jump to floor") {
                ForEach(Region.allCases, id: \.self) { region in
                    let floors = depths.filter { Region.at($0) == region }
                    if !floors.isEmpty {
                        Section(region.rawValue) {
                            ForEach(floors, id: \.self) { depth in
                                Button { jump(depth) } label: {
                                    if marked.contains(depth) {
                                        Label("Floor \(depth) · Match", systemImage: "checkmark.circle.fill")
                                    } else { Text("Floor \(depth)") }
                                }
                            }
                        }
                    }
                }
            }
            .fixedSize().controlSize(.small)
        }
        .padding(.horizontal).padding(.vertical, 9)
        .background(Color.panel)
    }
}
