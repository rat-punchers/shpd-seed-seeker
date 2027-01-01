// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit

struct BlanketGuide: View {
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    Text("Filter the items you already need").font(.title2.bold())
                    Text("A blanket must match at least one required item or Arcane Resin donor. It never adds another item.")
                        .foregroundStyle(.secondary)
                    VStack(alignment: .leading, spacing: 14) {
                        Label("Example search", systemImage: "magnifyingglass").font(.headline)
                        ForEach(["wand_lightning", "wand_disintegration", "wand_frost"], id: \.self) { id in
                            if let item = ItemCatalog.findById(id) {
                                HStack {
                                    ItemSpriteView(item: item, pointSize: 30)
                                    Text(item.name)
                                    Spacer()
                                    Text("+2 or higher").font(.caption.bold()).foregroundStyle(AppTheme.upgrade)
                                }
                            }
                        }
                        Divider()
                        Label("Blanket", systemImage: "square.3.layers.3d")
                            .font(.headline).foregroundStyle(AppTheme.lavender)
                        Text("Any wand · Exactly +3 · Wandmaker")
                        Text("One of the three wands must be the Wandmaker’s +3 reward.")
                            .font(.subheadline).foregroundStyle(.secondary)
                    }.fieldPanel()
                    Text("Every filter in a blanket applies to the same item. Separate blankets can match the same item or different ones.")
                        .font(.subheadline).foregroundStyle(.secondary)
                }
                .frame(maxWidth: 560).padding(20).frame(maxWidth: .infinity)
            }
            .background(AppTheme.background)
            .navigationTitle("Blanket requirements").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        }.presentationBackground(AppTheme.background)
    }
}
