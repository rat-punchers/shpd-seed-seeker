// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipData
import android.content.ClipboardManager
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.BuildConfig
import java.text.NumberFormat

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ConnectPanel(controller: ControllerSession, hostDraft: HostDraft, draft: HostLink, searching: Boolean) {
    val status = controller.status
    if (searching) ClusterError("Stop the local search before hosting or connecting.")
    DeviceCard {
        Text("Host on this device", style = MaterialTheme.typography.titleMedium)
        var showNetwork by remember { mutableStateOf(false) }
        NetworkDisclosure(hostDraft, showNetwork) { showNetwork = !showNetwork }
        if (showNetwork) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = hostDraft.host,
                    onValueChange = { hostDraft.host = it },
                    label = { Text("Bind IPv4") },
                    placeholder = { Text(ControllerSession.DEFAULT_HOST) },
                    singleLine = true,
                    isError = !hostDraft.validHost,
                    modifier = Modifier.weight(1f),
                )
                OutlinedTextField(
                    value = hostDraft.portText,
                    onValueChange = { hostDraft.portText = it },
                    label = { Text("Port") },
                    singleLine = true,
                    isError = !hostDraft.validPort,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    modifier = Modifier.width(108.dp),
                )
            }
            if (!hostDraft.validPort) ClusterError("Enter a port from 1 to 65535.")
            if (!hostDraft.validHost) ClusterError("Enter a single IPv4 address.")
            TextButton(onClick = {
                hostDraft.host = ControllerSession.DEFAULT_HOST
                hostDraft.portText = ControllerSession.DEFAULT_PORT.toString()
            }) { Text("Restore defaults") }
        }
        Text(
            if (isLoopbackIpv4(hostDraft.host.trim())) "Only this device can connect. Nearby discovery is off."
            else "Use a trusted LAN or tailnet. Hosting or connecting replaces any other controller.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Button(
            onClick = {
                hostDraft.port?.let { port ->
                    draft.take()
                    controller.host(hostDraft.host, port)
                }
            },
            enabled = !searching && hostDraft.canHost,
            shapes = ButtonDefaults.shapes(),
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
        ) { Text("Start hosting", style = MaterialTheme.typography.titleMedium) }
    }
    DeviceCard {
        Text("Or connect to an external host", style = MaterialTheme.typography.titleMedium)
        Text(
            "Keep the controller link private.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        PasteLinkButton("Paste controller link", draft.origin == null, draft::paste)
        if (draft.invalid) ClusterError("Copy the private controller link from the host terminal and paste it here.")
        draft.origin?.let {
            Text("Host · $it", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.secondary)
            TextButton(onClick = { draft.take() }) { Text("Clear link") }
        }
        Button(
            onClick = { controller.connect(draft) },
            enabled = !searching && draft.origin != null,
            shapes = ButtonDefaults.shapes(),
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
        ) { Text("Connect", style = MaterialTheme.typography.titleMedium) }
    }
    val error = when {
        draft.invalid -> null
        draft.origin != null -> null
        status.state == ControllerState.ERROR -> status.error ?: "Disconnected. Start hosting or paste a controller link."
        else -> null
    }
    error?.let { ClusterError(it) }
    if (BuildConfig.USE_DEMO_ENGINE) {
        Text(
            "Demo searches stay local. Use Canary or release to search with helpers.",
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ControllerActions(controller: ControllerSession, searching: Boolean, onDismiss: () -> Unit) {
    if (!controller.status.active) return
    val hosting = controller.status.hosting
    var confirm by remember { mutableStateOf(false) }
    if (confirm) {
        Column {
            Text(
                if (hosting) "Stop searching and stop hosting? Finder keeps your results."
                else "Stop searching and disconnect? Finder keeps your results.",
                style = MaterialTheme.typography.bodyMedium,
            )
            FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                TextButton(onClick = { confirm = false }) { Text("Cancel") }
                TextButton(onClick = controller::disconnect) {
                    Text(if (hosting) "Stop hosting" else "Stop and disconnect", color = MaterialTheme.colorScheme.error)
                }
            }
        }
        return
    }
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        TextButton(
            onClick = {
                val stopsSearch = (searching && controller.distributesSearches) || controller.status.searching
                if (stopsSearch) confirm = true else controller.disconnect()
            },
            modifier = Modifier.heightIn(min = 52.dp),
        ) { Text(if (hosting) "Stop hosting" else "Disconnect", color = MaterialTheme.colorScheme.error) }
        Button(
            onClick = onDismiss,
            shapes = ButtonDefaults.shapes(),
            modifier = Modifier.heightIn(min = 52.dp),
        ) { Text("Back to Finder", style = MaterialTheme.typography.titleMedium) }
    }
}

@Composable
internal fun ControllerPanel(controller: ControllerSession) {
    val status = controller.status
    val colors = MaterialTheme.colorScheme
    Text(status.summary, style = MaterialTheme.typography.titleLarge)
    Surface(shape = MaterialTheme.shapes.large, color = colors.secondaryContainer) {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            ClusterBalance(status)
            if (status.waiting) Text("Enable this device or an online helper to continue.")
            ScanCounts(status.total)
        }
    }
    status.error?.let { ClusterError(it) }
    Text(
        "Leaving the app stops distributed searches.",
        style = MaterialTheme.typography.bodySmall,
        color = colors.onSurfaceVariant,
    )
    DeviceCard {
        DeviceSwitch("This device", status.local, enabled = true, onChange = controller::setLocal)
        Text(
            if (status.local) "Workers and GPU from Search settings" else "Only helpers scan new seeds",
            style = MaterialTheme.typography.bodySmall,
            color = colors.onSurfaceVariant,
        )
        ScanCounts(status.device)
    }
    val peers = status.peers
    Text("Helpers (${peers.size})", style = MaterialTheme.typography.titleMedium)
    BroadcastInfoCard(status, controller.loopbackOnly)
    peers.forEach { peer -> key(peer.id) { PeerCard(controller, peer) } }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun BroadcastInfoCard(status: ControllerStatus, loopbackOnly: Boolean) {
    val origin = status.origin
    val localAddress = status.loopbackOrigin
    val context = LocalContext.current
    var copied by remember(origin) { mutableStateOf(false) }
    DeviceCard {
        Text(
            when {
                loopbackOnly -> "This device only"
                status.hosting && localAddress -> "No network address available"
                localAddress -> "Controller on this device"
                status.hosting -> "Broadcasting on LAN and tailnet"
                else -> "Open for LAN and tailnet helpers"
            },
            style = MaterialTheme.typography.titleSmall,
        )
        Text(
            origin ?: "Waiting for a host address…",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (loopbackOnly || (status.hosting && localAddress)) {
            Text(
                if (loopbackOnly) "Discovery is off. Restart hosting on 0.0.0.0 to let nearby devices join."
                else "Join a trusted LAN or tailnet to share this host.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        origin?.takeUnless { localAddress }?.let { address ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalButton(
                    onClick = {
                        copied = runCatching {
                            val clip = ClipData.newPlainText("Cluster address", address)
                            checkNotNull(context.getSystemService(ClipboardManager::class.java)).setPrimaryClip(clip)
                            true
                        }.getOrDefault(false)
                    },
                    shapes = ButtonDefaults.shapes(),
                ) { Text("Copy address") }
                if (copied) {
                    Text(
                        "Address copied",
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }
            }
        }
    }
}

@Composable
internal fun ScanCounts(metrics: ScanMetrics) {
    val numbers = remember { NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 } }
    FlowRow(
        Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        for ((label, count) in listOf(
            "Seeds/s" to numbers.format(metrics.rate),
            "Tested" to numbers.format(metrics.tested),
            "Matches" to numbers.format(metrics.matches),
        )) {
            Column(Modifier.semantics(mergeDescendants = true) {}) {
                Text(label, style = MaterialTheme.typography.labelSmall)
                Text(
                    count,
                    style = MaterialTheme.typography.titleSmall,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                )
            }
        }
    }
}

@Composable
internal fun ClusterError(message: String) {
    Text(
        message,
        color = MaterialTheme.colorScheme.error,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    )
}
