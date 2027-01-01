// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.seedseeker.app.model.QueryPreset
import dev.seedseeker.app.model.RequirementEditor
import dev.seedseeker.app.model.ResinCondition

/** A shortcut into saved searches, with a preview before replacing a draft. */
@Composable
internal fun PresetShelf(
    presets: List<QueryPreset>,
    compact: Boolean,
    onApply: (QueryPreset) -> Unit,
    onManage: () -> Unit,
) {
    if (presets.isEmpty()) return
    var preview by remember { mutableStateOf<QueryPreset?>(null) }
    val sorted = remember(presets) { presets.sortedBy { it.isBuiltIn } }
    // Short windows already have a Presets button in the app bar.
    if (compact) {
        Spacer(Modifier.height(8.dp))
    } else Row(
        Modifier.fillMaxWidth().padding(start = 4.dp, top = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text("Quick presets", style = MaterialTheme.typography.titleMedium)
        TextButton(onClick = onManage) { Text("Manage") }
    }
    LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(sorted, key = { it.id }) { preset ->
            val depth = preset.query.maximumDepth
            val color = floorRegionColor(depth)
            val summary = Modifier.clearAndSetSemantics {
                contentDescription = "Preview ${preset.name}, through floor $depth"
            }
            val interaction = remember { MutableInteractionSource() }
            Surface(
                onClick = { preview = preset },
                shape = MaterialTheme.shapes.large,
                color = MaterialTheme.colorScheme.surfaceContainer,
                interactionSource = interaction,
                modifier = Modifier.width(if (compact) 160.dp else 166.dp).pressScale(interaction),
            ) {
                val labels = @Composable {
                    Text(
                        preset.name, style = MaterialTheme.typography.titleSmall,
                        autoSize = TextAutoSize.StepBased(12.sp, 14.sp),
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                    Text("Through floor $depth", style = MaterialTheme.typography.labelMedium, color = color)
                }
                if (compact) {
                    Row(
                        summary.heightIn(min = 54.dp).padding(horizontal = 10.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        preset.query.requirements.firstOrNull { !it.blanket }?.let { first ->
                            SpriteTile(item = first.item, wildcardKind = first.kind, tileSize = 28)
                        }
                        Column { labels() }
                    }
                } else {
                    Column(summary.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        PresetSprites(preset)
                        labels()
                    }
                }
            }
        }
    }
    preview?.let { preset ->
        PresetPreview(
            preset = preset,
            onApply = {
                preview = null
                onApply(preset)
            },
            onDismiss = { preview = null },
        )
    }
}

@Composable
internal fun PresetPreview(preset: QueryPreset, onApply: () -> Unit, onDismiss: () -> Unit) {
    val query = preset.query
    val board = remember(query) {
        RequirementEditor.view(
            query.requirements, ResinCondition.of(query.arcaneResin, query.arcaneResinAuto, query.arcaneResinFilter),
        )
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { PresetSprites(preset) },
        title = { Text(preset.name, maxLines = 2, overflow = TextOverflow.Ellipsis) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(
                    scopeSummaryText(query.maximumDepth, query.requireBlacksmith, query.excludeBlacksmithRewards,
                        query.wandmakerQuest, query.challenges),
                    style = MaterialTheme.typography.titleSmall, color = floorRegionColor(query.maximumDepth),
                )
                board.items.forEach { item ->
                    val label = if (item.blanket) "Blanket · " else ""
                    Text(label + item.chips.joinToString(" or ") { it.description })
                }
                board.resin?.let { Text(it.description) }
                query.floorRequirements.forEach { Text(it.description) }
                if (!query.autoApplyTrinket) Text("AutoTrinket off")
                HorizontalDivider()
                Text("This replaces your current search. Saved seeds stay in the pool.")
            }
        },
        confirmButton = { Button(onClick = onApply) { Text("Use preset") } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}
