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
    if (local + others == 0.0) return
    val fraction = (local / (local + others)).toFloat()
    val localPercent = (fraction * 100 + 0.5f).toInt()
    Text("Scan speed by source", style = MaterialTheme.typography.labelLarge)
    Box(Modifier.fillMaxWidth().height(10.dp).clip(MaterialTheme.shapes.small)
        .background(MaterialTheme.colorScheme.tertiary)) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(fraction).background(MaterialTheme.colorScheme.secondary))
    }
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Text("This device · $localPercent%", style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSecondaryContainer)
        Text("Helpers · ${100 - localPercent}%", style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.tertiary)
    }
}
