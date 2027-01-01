// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp

@Composable
internal fun NetworkDisclosure(draft: HostDraft, expanded: Boolean, toggle: () -> Unit) {
    val host = draft.host.trim().ifBlank { ControllerSession.DEFAULT_HOST }
    val scope = if (host == ControllerSession.DEFAULT_HOST) "All interfaces" else host
    Surface(
        onClick = toggle, shape = MaterialTheme.shapes.medium,
        color = MaterialTheme.colorScheme.surfaceContainerHighest,
        modifier = Modifier.fillMaxWidth().semantics { stateDescription = if (expanded) "Expanded" else "Collapsed" },
    ) {
        Row(Modifier.heightIn(min = 56.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text("Network settings", style = MaterialTheme.typography.titleMedium)
                Text(
                    if (draft.canHost) "$scope · Port ${draft.port}" else "Check your address and port",
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (draft.canHost) MaterialTheme.colorScheme.secondary else MaterialTheme.colorScheme.error,
                )
            }
            Icon(if (expanded) Icons.Filled.KeyboardArrowUp else Icons.Filled.KeyboardArrowDown, null)
        }
    }
}

/** Keep presets distinct on small handsets. The slider provides all intermediate counts. */
internal fun workerOptions(ceiling: Int) = buildList {
    if (ceiling <= 1) return@buildList
    add("One" to 1)
    if (ceiling >= 3) add("Balanced" to ((ceiling + 1) / 2))
    add("All" to ceiling)
}

@Composable
internal fun WorkerShortcuts(workers: Int, ceiling: Int, enabled: Boolean, change: (Int) -> Unit) {
    val options = workerOptions(ceiling)
    if (options.isEmpty()) return
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        options.forEach { (name, count) ->
            FilterChip(
                selected = workers == count, enabled = enabled, onClick = { change(count) },
                label = { Text(name) },
                modifier = Modifier.semantics { stateDescription = if (count == 1) "1 worker" else "$count workers" },
            )
        }
    }
    Text(
        when {
            workers == 1 -> "One core keeps battery use lower."
            workers == ceiling -> "All cores can drain the battery quickly and warm up this device."
            else -> "Use some of the available cores to balance speed and battery use."
        },
        style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
internal fun WorkerMeter(active: Int, capacity: Int) {
    if (capacity < 1) return
    val colors = MaterialTheme.colorScheme
    // At most 16 segments. Draw fractions for larger machines, no node per physical core.
    val n = minOf(16, capacity)
    Row(Modifier.fillMaxWidth().height(10.dp), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        repeat(n) { index ->
            val share = (active.toFloat() / capacity * n - index).coerceIn(0f, 1f)
            Box(Modifier.weight(1f).fillMaxHeight().clip(MaterialTheme.shapes.small).background(colors.outlineVariant)) {
                Box(Modifier.fillMaxHeight().fillMaxWidth(share).background(colors.secondary))
            }
        }
    }
}

@Composable
internal fun ClusterBalance(status: ControllerStatus) {
    val local = status.device.rate.coerceAtLeast(0.0)
    val others = status.peers.sumOf { it.metrics.rate.coerceAtLeast(0.0) }
    val online = status.peers.count { it.online }
    if (local + others == 0.0) {
        Text(
            if (status.searching) "Waiting for scan rates" else "Start a search in Finder when you’re ready.",
            style = MaterialTheme.typography.bodyMedium,
        )
        return
    }
    val fraction = (local / (local + others)).toFloat()
    val localPercent = (fraction * 100 + 0.5f).toInt()
    Text("Scan speed by source", style = MaterialTheme.typography.titleSmall)
    Box(Modifier.fillMaxWidth().height(10.dp).clip(MaterialTheme.shapes.small)
        .background(MaterialTheme.colorScheme.tertiary)) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(fraction).background(MaterialTheme.colorScheme.secondary))
    }
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Text("This device · $localPercent%", style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSecondaryContainer)
        Text("$online online · ${100 - localPercent}%", style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.tertiary)
    }
}
