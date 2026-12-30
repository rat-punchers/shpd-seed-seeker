// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import java.text.NumberFormat
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PairHelper(session: HelperSession, searching: Boolean) {
    Text(
        "Only join a trusted controller on your LAN or tailnet. The controller starts searches and receives matches.",
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.tertiary,
    )
    NearbyControllers(session, searching)
    OutlinedTextField(
        value = session.address,
        onValueChange = { session.address = it },
        label = { Text("Host address") },
        placeholder = { Text("192.168.1.20:46003") },
        supportingText = { Text("LAN IP, tailnet IP, or http://host:port") },
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
    HelperDestination(session)
    if (searching) Text("Stop the local search before joining.", style = MaterialTheme.typography.bodyMedium)
    OutlinedTextField(
        value = session.name,
        onValueChange = { session.name = it },
        label = { Text("Device name") },
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
        isError = !session.validName,
        supportingText = if (session.validName) null else ({ Text("Use 1–40 characters on one line.") }),
    )
    WorkerSlider("Worker limit", session.capacity, session.ceiling) { session.capacity = it }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun NearbyControllers(session: HelperSession, searching: Boolean) {
    val scope = rememberCoroutineScope()
    DeviceCard {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text("Nearby controllers", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            TextButton(
                onClick = { scope.launch { session.refreshDiscovery() } },
                enabled = !session.discovering,
            ) { Text("Refresh") }
        }
        if (session.discovering) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                Text(
                    "Scanning LAN and tailnet…",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        } else if (session.discovered.isEmpty()) {
            Text(
                "No nearby controllers found. Tap Refresh or enter a host address below.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        session.discovered.forEach { host ->
            key(host.origin) {
                DiscoveredHostRow(
                    host = host,
                    enabled = !searching && session.canJoinHost(host),
                    onJoin = { session.join(host.origin) },
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun DiscoveredHostRow(host: DiscoveredHost, enabled: Boolean, onJoin: () -> Unit) {
    val sourceLabel = when (host.source) {
        "lan" -> "LAN"
        "tailnet" -> "Tailnet"
        else -> host.source.ifEmpty { "Network" }
    }
    val peersLabel = if (host.peers == 1) "1 helper" else "${host.peers} helpers"
    Surface(shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.surfaceContainer) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(host.name, style = MaterialTheme.typography.titleSmall)
                Text(
                    "$sourceLabel · $peersLabel",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    host.origin,
                    style = MaterialTheme.typography.bodySmall,
                    fontFamily = FontFamily.Monospace,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                if (!host.compatible) {
                    Text(
                        "Incompatible version",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }
            FilledTonalButton(
                onClick = onJoin,
                enabled = enabled,
                shapes = ButtonDefaults.shapes(),
            ) { Text("Join") }
        }
    }
}

@Composable
internal fun HelperDestination(session: HelperSession) {
    session.origin?.let { host ->
        Text("Host · $host", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.secondary)
    }
    val status = session.status
    if (status.error != null || status.state == HelperState.ERROR) {
        Text(
            status.error ?: "Unable to join. Check the host address and try again.",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.error,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
    }
}

@Composable
internal fun HelperProgress(status: HelperStatus) {
    val label = when (status.state) {
        HelperState.CONNECTING -> "Connecting…"
        HelperState.READY -> "Ready for searches"
        HelperState.SEARCHING -> "Searching"
        HelperState.DISABLED -> "Disabled by controller"
        HelperState.RECONNECTING -> "Reconnecting…"
        HelperState.IDLE, HelperState.ERROR -> return
    }
    val numbers = remember { NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 } }
    Surface(shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.surfaceContainerHighest) {
        Column(Modifier.fillMaxWidth().padding(20.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(status.name, style = MaterialTheme.typography.titleLarge)
            Text(
                label,
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            )
            Text(
                "Workers · ${status.active} active · ${status.workers} assigned · ${status.capacity} max",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            HorizontalDivider()
            HelperMetric("Tested", numbers.format(status.tested))
            HelperMetric("Matches", numbers.format(status.matches))
            HelperMetric("Seeds/s", numbers.format(status.rate))
        }
    }
}

@Composable
private fun HelperMetric(label: String, value: String) {
    FlowRow(
        Modifier.fillMaxWidth().semantics(mergeDescendants = true) {},
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(label, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(value, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold)
    }
}
