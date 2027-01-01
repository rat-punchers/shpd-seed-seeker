// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.FLOOR_LIMIT_OPTIONS
import dev.seedseeker.app.model.normalizeFloorLimit

private val regions = FLOOR_LIMIT_OPTIONS.groupBy(::floorRegion).values.map { it.last() }

/** Each shortcut ends at its region's last searchable floor, including the shop on 20. */
@Composable
internal fun DungeonPicker(limit: Int, enabled: Boolean, onChange: (Int) -> Unit) {
    var expanded by remember { mutableStateOf(false) }
    val haptic = LocalHapticFeedback.current
    val colors = MaterialTheme.colorScheme
    val current = normalizeFloorLimit(limit)
    fun select(depth: Int) {
        expanded = false
        if (depth == current || !enabled) return
        haptic.performHapticFeedback(HapticFeedbackType.SegmentTick)
        onChange(depth)
    }
    Column {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp)
                .clip(MaterialTheme.shapes.medium)
                .clickable(enabled = enabled, role = Role.Button, onClickLabel = "Choose an exact floor") { expanded = true }
                .padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Search through", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            Text("Floor $current", color = colors.primary, style = MaterialTheme.typography.titleMedium)
            Icon(Icons.Filled.KeyboardArrowDown, null, tint = colors.primary)
        }
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            // Keep the five destinations on one line while allowing larger system fonts to scroll.
            val minSegment = maxOf(52.dp, 50.dp * LocalDensity.current.fontScale)
            SingleChoiceSegmentedButtonRow(
                Modifier.horizontalScroll(rememberScrollState()).width(maxOf(maxWidth, minSegment * regions.size)),
            ) {
                regions.forEachIndexed { index, end ->
                    val name = floorRegion(end)
                    val currentRegion = name == floorRegion(current)
                    SegmentedButton(
                        selected = currentRegion,
                        onClick = { select(end) },
                        enabled = enabled,
                        shape = SegmentedButtonDefaults.itemShape(index, regions.size),
                        icon = {},
                        contentPadding = PaddingValues(horizontal = 2.dp),
                        modifier = Modifier.heightIn(min = 48.dp).semantics {
                            contentDescription = "$name, search through floor $end"
                            if (currentRegion) stateDescription = "Through floor $current"
                        },
                    ) {
                        Text(name.substringAfterLast(' '), style = MaterialTheme.typography.labelMedium, maxLines = 1)
                    }
                }
            }
        }
    }
    if (expanded && enabled) {
        FloorSheet(
            title = "Search through floor", floors = FLOOR_LIMIT_OPTIONS, current = current,
            onSelect = ::select, onDismiss = { expanded = false },
        )
    }
}

/** Finder offers valid limits. Scout offers precisely the headings in this world's list. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
internal fun FloorSheet(
    title: String,
    floors: List<Int>,
    current: Int?,
    matched: Set<Int> = emptySet(),
    onSelect: (Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = colors.surfaceContainer,
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, bottom = 24.dp).selectableGroup(),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(title, style = MaterialTheme.typography.headlineSmall, modifier = Modifier.semantics { heading() })
            if (matched.isNotEmpty()) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Icon(Icons.Filled.Star, null, Modifier.size(18.dp), tint = colors.tertiary)
                    Text("Floors with matching items", style = MaterialTheme.typography.bodyMedium)
                }
            }
            floors.groupBy(::floorRegion).forEach { (region, depths) ->
                Text(
                    region, Modifier.padding(top = 6.dp).semantics { heading() },
                    style = MaterialTheme.typography.titleSmall, color = colors.onSurfaceVariant,
                )
                FlowRow(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                    maxItemsInEachRow = 5,
                ) {
                    depths.forEach { depth ->
                        val selected = depth == current
                        val hasMatch = depth in matched
                        Box(
                            Modifier.weight(1f).sizeIn(minWidth = 48.dp, minHeight = 52.dp)
                                .clip(MaterialTheme.shapes.small)
                                .background(if (selected) colors.primary else colors.surfaceContainerHighest)
                                .selectable(selected, role = Role.RadioButton) { onSelect(depth) }
                                .semantics {
                                    contentDescription = "Floor $depth" + if (hasMatch) ", matching items" else ""
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                "$depth", style = MaterialTheme.typography.titleMedium,
                                color = if (selected) colors.onPrimary else colors.onSurface,
                            )
                            if (hasMatch) {
                                Icon(
                                    Icons.Filled.Star, null,
                                    Modifier.align(Alignment.TopEnd).padding(5.dp).size(14.dp),
                                    tint = if (selected) colors.onPrimary else colors.tertiary,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}
