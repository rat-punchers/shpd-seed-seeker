// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import dev.seedseeker.app.model.QueryPreset

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PresetsDialog(
    presets: List<QueryPreset>,
    onApplyPreset: (QueryPreset) -> Unit,
    onSavePreset: (String) -> Unit,
    onDeletePreset: (QueryPreset) -> Unit,
    onDismiss: () -> Unit,
) {
    var presetName by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = {
            ShapeBackdrop(MaterialShapes.Sunny, MaterialTheme.colorScheme.tertiaryContainer, Modifier.size(52.dp)) {
                Icon(Icons.Filled.Star, contentDescription = null, tint = MaterialTheme.colorScheme.onTertiaryContainer)
            }
        },
        title = { Text("Presets") },
        text = {
            Column(
                Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                presets.forEachIndexed { index, preset ->
                    PresetRow(
                        preset = preset,
                        onApply = {
                            onApplyPreset(preset)
                            onDismiss()
                        },
                        onDelete = { onDeletePreset(preset) },
                        modifier = Modifier.springEntrance(delayMillis = index * 35),
                    )
                }
                Spacer(Modifier.height(8.dp))
                OutlinedTextField(
                    value = presetName,
                    onValueChange = { presetName = it },
                    label = { Text("New preset name") },
                    singleLine = true,
                    shape = MaterialTheme.shapes.large,
                    modifier = Modifier.fillMaxWidth(),
                )
                val saveInteraction = remember { MutableInteractionSource() }
                Button(
                    onClick = {
                        onSavePreset(presetName)
                        presetName = ""
                    },
                    enabled = presetName.isNotBlank(),
                    shapes = ButtonDefaults.shapes(),
                    interactionSource = saveInteraction,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).pressScale(saveInteraction),
                ) { Text("Save current query") }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Done") }
        },
    )
}

/** A preset: a peek at the items it asks for, its name, and — for your own — a delete. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun PresetRow(preset: QueryPreset, onApply: () -> Unit, onDelete: () -> Unit, modifier: Modifier = Modifier) {
    val interaction = remember { MutableInteractionSource() }
    Surface(
        onClick = onApply,
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainerHighest,
        interactionSource = interaction,
        modifier = modifier.fillMaxWidth().pressScale(interaction, pressed = 0.96f),
    ) {
        Row(Modifier.padding(start = 8.dp, top = 6.dp, bottom = 6.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            PresetSprites(preset)
            Spacer(Modifier.width(8.dp))
            Text(
                preset.name,
                style = MaterialTheme.typography.bodyLarge,
                modifier = Modifier.weight(1f),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (!preset.isBuiltIn) {
                FilledTonalIconButton(
                    onClick = onDelete,
                    shapes = IconButtonDefaults.shapes(),
                    modifier = Modifier.size(36.dp),
                ) {
                    Icon(Icons.Filled.Delete, contentDescription = "Delete ${preset.name}", modifier = Modifier.size(18.dp))
                }
            }
        }
    }
}

@Composable
internal fun PresetSprites(preset: QueryPreset) {
    // The first few distinct items, fanned like a hand of cards, the
    // first on top. A repeat would draw the same sprite twice.
    Box(Modifier.width(56.dp).height(36.dp)) {
        if (preset.query.requirements.none { !it.blanket }) {
            RegionArt(preset.query.maximumDepth, floorRegionColor(preset.query.maximumDepth), Modifier.size(36.dp))
        }
        preset.query.requirements
            .filterNot { it.blanket }
            .distinctBy { it.item ?: it.kind }
            .take(3)
            .forEachIndexed { index, requirement ->
                SpriteTile(
                    item = requirement.item,
                    wildcardKind = requirement.kind,
                    tileSize = 30,
                    modifier = Modifier
                        .zIndex(-index.toFloat())
                        .padding(start = (index * 12).dp, top = 3.dp)
                        .rotate((index - 1) * 8f),
                )
            }
    }
}
