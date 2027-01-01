// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.engine.ScoutMatches
import dev.seedseeker.app.model.ScoutWorld
import kotlinx.coroutines.launch

/** Resolve jumps against the actual list so an open map or an artifact deck can't shift a target. */
@Composable
internal fun ScoutFloorPicker(
    world: ScoutWorld,
    rows: List<ScoutListRow>,
    matches: ScoutMatches?,
    listState: LazyListState,
    header: ScoutHeaderScrollState,
    enabled: Boolean,
) {
    val headings = remember(rows) {
        rows.mapIndexedNotNull { index, row ->
            (row as? ScoutListRow.Heading)?.let { it.depth to index }
        }.toMap()
    }
    if (headings.isEmpty()) return
    val scope = rememberCoroutineScope()
    var expanded by remember(world.seed) { mutableStateOf(false) }
    FilledTonalButton(
        onClick = { expanded = true },
        enabled = enabled,
        contentPadding = PaddingValues(start = 14.dp, end = 6.dp),
    ) {
        Text("Floors")
        Icon(Icons.Filled.KeyboardArrowDown, null)
    }
    if (expanded && enabled) {
        val current by remember(headings, listState) {
            derivedStateOf { headings.entries.lastOrNull { it.value <= listState.firstVisibleItemIndex }?.key }
        }
        val matched = matches?.items.orEmpty().mapNotNull { world.items.getOrNull(it)?.depth }.toSet()
        FloorSheet(
            title = "Jump to floor",
            floors = headings.keys.toList(),
            current = current,
            matched = matched,
            onSelect = { depth ->
                expanded = false
                header.consume(-header.maxOffset)
                scope.launch { listState.scrollToItem(headings.getValue(depth)) }
            },
            onDismiss = { expanded = false },
        )
    }
}
