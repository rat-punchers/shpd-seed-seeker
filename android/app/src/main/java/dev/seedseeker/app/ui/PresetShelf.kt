// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.QueryPreset
import dev.seedseeker.app.model.RequirementEditor
import dev.seedseeker.app.model.ResinCondition

/** A shortcut into saved searches, with a preview before replacing a draft. */
@Composable
internal fun PresetShelf(
    presets: List<QueryPreset>,
    onApply: (QueryPreset) -> Unit,
    onManage: () -> Unit,
) {
    if (presets.isEmpty()) return
    var preview by remember { mutableStateOf<QueryPreset?>(null) }
    val sorted = remember(presets) { presets.sortedBy { it.isBuiltIn } }
    Row(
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
            val interaction = remember { MutableInteractionSource() }
            Surface(
                onClick = { preview = preset },
                shape = MaterialTheme.shapes.large,
                color = MaterialTheme.colorScheme.surfaceContainer,
                interactionSource = interaction,
                modifier = Modifier.width(166.dp).pressScale(interaction),
            ) {
                Column(
                    Modifier.padding(14.dp).clearAndSetSemantics {
                        contentDescription = "Preview ${preset.name}, through floor $depth"
                    },
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Row(
                        Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        PresetSprites(preset)
                        RegionArt(depth, color, Modifier.size(24.dp, 18.dp))
                    }
                    Text(preset.name, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text("Through floor $depth", style = MaterialTheme.typography.labelMedium, color = color)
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
