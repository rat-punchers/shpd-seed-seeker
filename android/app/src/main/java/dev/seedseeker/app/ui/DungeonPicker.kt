// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.TextAutoSize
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
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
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
            Text("Floor $current", color = floorRegionColor(current), style = MaterialTheme.typography.titleMedium)
            Icon(Icons.Filled.KeyboardArrowDown, null, tint = floorRegionColor(current))
        }
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val width = maxOf(56.dp, (maxWidth - 12.dp) / regions.size)
            Row(
                Modifier.selectableGroup().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                regions.forEachIndexed { index, end ->
                    val name = floorRegion(end)
                    val accent = floorRegionColor(end)
                    val currentRegion = name == floorRegion(current)
                    val interaction = remember { MutableInteractionSource() }
                    val surface by animateColorAsState(when {
                        currentRegion -> accent
                        end < current -> accent.copy(alpha = 0.16f)
                        else -> colors.surfaceContainerHigh
                    }, label = "region-background")
                    val ink by animateColorAsState(when {
                        currentRegion -> colors.surfaceContainerLowest
                        end < current -> accent
                        else -> colors.onSurfaceVariant
                    }, label = "region-ink")
                    val start = if (index == 0) 22.dp else 6.dp
                    val finish = if (index == regions.lastIndex) 22.dp else 6.dp
                    Column(
                        Modifier.width(width).pressScale(interaction)
                            .clip(RoundedCornerShape(start, finish, finish, start))
                            .background(surface)
                            .selectable(
                                selected = currentRegion, enabled = enabled, role = Role.RadioButton,
                                interactionSource = interaction, indication = ripple(),
                                onClick = { select(end) },
                            ).semantics {
                                contentDescription = "$name, search through floor $end"
                                if (currentRegion) stateDescription = "Through floor $current"
                            }.padding(vertical = 10.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        RegionArt(end, ink, Modifier.size(32.dp, 24.dp))
                        Text(
                            name.substringAfterLast(' '), color = ink, style = MaterialTheme.typography.labelMedium,
                            autoSize = TextAutoSize.StepBased(8.sp, 12.sp), fontWeight = FontWeight.Bold, maxLines = 1,
                        )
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
                val accent = floorRegionColor(depths.first())
                Row(
                    Modifier.padding(top = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    RegionArt(depths.first(), accent, Modifier.size(24.dp, 18.dp))
                    Text(region, style = MaterialTheme.typography.titleSmall, color = accent)
                }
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
                                .clip(if (selected) CircleShape else MaterialTheme.shapes.medium)
                                .background(if (selected) accent else accent.copy(alpha = 0.12f))
                                .selectable(selected, role = Role.RadioButton) { onSelect(depth) }
                                .semantics {
                                    contentDescription = "Floor $depth" + if (hasMatch) ", matching items" else ""
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                "$depth", style = MaterialTheme.typography.titleMedium,
                                color = if (selected) colors.surfaceContainerLowest else accent,
                            )
                            if (hasMatch) {
                                Icon(
                                    Icons.Filled.Star, null,
                                    Modifier.align(Alignment.TopEnd).padding(5.dp).size(14.dp),
                                    tint = if (selected) colors.surfaceContainerLowest else colors.tertiary,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}
