// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Add
import androidx.compose.material3.FilledTonalButton
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.zIndex
import dev.seedseeker.app.model.QueryPreset
import dev.seedseeker.app.model.RequirementEditor
import dev.seedseeker.app.model.ResinCondition

@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalMaterial3Api::class)
@Composable
internal fun PresetsDialog(
    presets: List<QueryPreset>,
    onApplyPreset: (QueryPreset) -> Unit,
    onSavePreset: (String) -> Unit,
    onDeletePreset: (QueryPreset) -> Unit,
    onDismiss: () -> Unit,
) {
    var presetName by rememberSaveable { mutableStateOf("") }
    var filter by rememberSaveable { mutableStateOf("") }
    var saving by rememberSaveable { mutableStateOf(false) }
    var preview by remember { mutableStateOf<QueryPreset?>(null) }
    var removing by remember { mutableStateOf<QueryPreset?>(null) }
    var replacing by remember { mutableStateOf<QueryPreset?>(null) }
    val visible = remember(presets, filter, saving) {
        val text = if (saving) "" else filter.trim()
        presets.filter { preset ->
            preset.name.contains(text, ignoreCase = true) || preset.query.requirements.any {
                (it.item?.name ?: it.kind.label).contains(text, ignoreCase = true)
            }
        }.sortedBy { it.isBuiltIn }
    }

    fun save() {
        onSavePreset(presetName.trim())
        saving = false
        filter = presetName.trim()
        presetName = ""
        replacing = null
    }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
    ) {
        Column(
            Modifier.fillMaxWidth().fillMaxHeight(.88f).navigationBarsPadding().padding(horizontal = 18.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            val focus = LocalFocusManager.current
            Row(verticalAlignment = Alignment.CenterVertically) {
                ShapeBackdrop(MaterialShapes.Sunny, MaterialTheme.colorScheme.tertiaryContainer, Modifier.size(42.dp)) {
                    Icon(Icons.Filled.Star, null, tint = MaterialTheme.colorScheme.onTertiaryContainer)
                }
                Spacer(Modifier.width(12.dp))
                Text("Presets", Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
                TextButton(onClick = onDismiss) { Text("Done") }
            }
            if (saving) {
                val field = remember { FocusRequester() }
                LaunchedEffect(Unit) { field.requestFocus() }
                OutlinedTextField(
                    value = presetName, onValueChange = { presetName = it },
                    label = { Text("New preset name") }, singleLine = true, shape = MaterialTheme.shapes.large,
                    modifier = Modifier.fillMaxWidth().focusRequester(field),
                )
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    TextButton(onClick = { focus.clearFocus(); saving = false }) { Text("Cancel") }
                    Button(onClick = {
                        replacing = presets.find { !it.isBuiltIn && it.name.equals(presetName.trim(), ignoreCase = true) }
                        focus.clearFocus()
                        if (replacing == null) save()
                    }, enabled = presetName.isNotBlank(), shapes = ButtonDefaults.shapes()) { Text("Save") }
                }
            } else OutlinedTextField(
                value = filter,
                onValueChange = { filter = it },
                leadingIcon = { Icon(Icons.Filled.Search, null) },
                label = { Text("Name or item") }, singleLine = true,
                shape = MaterialTheme.shapes.large,
                modifier = Modifier.fillMaxWidth(),
            )
            key(filter, saving) {
                LazyColumn(
                    Modifier.fillMaxWidth().weight(1f),
                    contentPadding = PaddingValues(bottom = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (visible.isEmpty()) item { Text("No matching presets") }
                    itemsIndexed(visible, key = { _, preset -> preset.id }) { index, preset ->
                        if (index == 0 || preset.isBuiltIn != visible[index - 1].isBuiltIn) {
                            Text(if (preset.isBuiltIn) "Built-in" else "Yours", modifier = Modifier.padding(vertical = 8.dp),
                                style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
                        }
                        PresetRow(
                            preset = preset,
                            onApply = { focus.clearFocus(); preview = preset },
                            onDelete = { focus.clearFocus(); removing = preset },
                        )
                    }
                }
            }
            if (!saving) FilledTonalButton(onClick = { focus.clearFocus(); saving = true },
                modifier = Modifier.fillMaxWidth().padding(bottom = 12.dp).heightIn(min = 48.dp)) {
                Icon(Icons.Filled.Add, null, Modifier.size(18.dp))
                Spacer(Modifier.width(6.dp))
                Text("Save current query")
            }
        }
    }
    preview?.let { preset ->
        PresetPreview(preset, onApply = { onApplyPreset(preset); onDismiss() }, onDismiss = { preview = null })
    }
    (removing ?: replacing)?.let { preset ->
        val deleting = removing != null
        val dismiss = { removing = null; replacing = null }
        AlertDialog(
            onDismissRequest = dismiss,
            title = { Text(if (deleting) "Delete preset?" else "Replace preset?") },
            text = { Text(if (deleting) "Remove “${preset.name}” from your presets? Your current search stays."
                else "Save this search over “${preset.name}”?") },
            confirmButton = {
                if (deleting) TextButton(onClick = { onDeletePreset(preset); dismiss() }) {
                    Text("Delete", color = MaterialTheme.colorScheme.error)
                } else Button(onClick = { save() }) { Text("Replace") }
            },
            dismissButton = { TextButton(onClick = dismiss) { Text("Cancel") } },
        )
    }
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
                preset.name, modifier = Modifier.weight(1f), style = MaterialTheme.typography.titleSmall,
                maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
            if (!preset.isBuiltIn) {
                FilledTonalIconButton(
                    onClick = onDelete,
                    shapes = IconButtonDefaults.shapes(),
                    modifier = Modifier.size(48.dp),
                ) {
                    Icon(Icons.Filled.Delete, contentDescription = "Delete ${preset.name}", modifier = Modifier.size(18.dp))
                }
            }
        }
    }
}

@Composable
private fun PresetSprites(preset: QueryPreset) {
    // The first few distinct items, fanned like a hand of cards, the
    // first on top. A repeat would draw the same sprite twice.
    Box(Modifier.width(56.dp).height(36.dp)) {
        if (preset.query.requirements.none { !it.blanket }) {
            Icon(Icons.Filled.Star, null, Modifier.size(30.dp), tint = floorRegionColor(preset.query.maximumDepth))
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

@Composable
private fun PresetPreview(preset: QueryPreset, onApply: () -> Unit, onDismiss: () -> Unit) {
    val query = preset.query
    val constraints = scopeSummaryText(
        maximumDepth = null,
        requireBlacksmith = query.requireBlacksmith,
        excludeBlacksmithRewards = query.excludeBlacksmithRewards,
        wandmakerQuest = query.wandmakerQuest,
        challenges = query.challenges,
    )
    val board = remember(query) {
        RequirementEditor.view(
            query.requirements, ResinCondition.of(query.arcaneResin, query.arcaneResinAuto, query.arcaneResinFilter),
        )
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
        modifier = Modifier.padding(horizontal = 16.dp).widthIn(max = 458.dp).fillMaxWidth(),
        icon = { PresetSprites(preset) },
        title = { Text(preset.name, maxLines = 2, overflow = TextOverflow.Ellipsis) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (constraints.isNotEmpty()) {
                    Text(constraints, style = MaterialTheme.typography.titleSmall, color = floorRegionColor(query.maximumDepth))
                }
                RequirementPills(board.items.filterNot { it.blanket }, board.resin)
                if (board.blanketCount > 0) {
                    Text("Blanket requirements", style = MaterialTheme.typography.labelLarge)
                    RequirementPills(board.items.filter { it.blanket })
                }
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
