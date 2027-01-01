// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp

/** Search settings offers valid limits. Scout offers precisely the headings in this world's list. */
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
                Text(
                    region, Modifier.padding(top = 6.dp).semantics { heading() },
                    style = MaterialTheme.typography.titleSmall, color = accent,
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
