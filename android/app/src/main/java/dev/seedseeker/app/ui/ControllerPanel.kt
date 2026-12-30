// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Build
import android.os.PersistableBundle
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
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
import kotlin.math.ceil

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ConnectPanel(controller: ControllerSession, hostDraft: HostDraft, draft: HostLink, searching: Boolean) {
    val status = controller.status
    Text("Use a trusted LAN or tailnet. Hosting or connecting replaces any other controller.",
        style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.tertiary)
    DeviceCard {
        Text("Host on this device", style = MaterialTheme.typography.titleMedium)
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                value = hostDraft.host, onValueChange = { hostDraft.host = it },
                label = { Text("Bind IPv4") }, singleLine = true,
                isError = !hostDraft.validHost, modifier = Modifier.weight(1f),
            )
            OutlinedTextField(
                value = hostDraft.portText, onValueChange = { hostDraft.portText = it },
                label = { Text("Port") }, singleLine = true,
                isError = !hostDraft.validPort,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.width(108.dp),
            )
        }
        Button(
            onClick = {
                hostDraft.port?.let { port ->
                    draft.take()
                    controller.host(hostDraft.host, port)
                }
            },
            enabled = !searching && hostDraft.canHost,
            shapes = ButtonDefaults.shapes(), modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
        ) { Text("Start hosting", style = MaterialTheme.typography.titleMedium) }
    }
    DeviceCard {
        Text("Or connect to an external host", style = MaterialTheme.typography.titleMedium)
        Text("Paste the private controller link printed by your host. Keep this link private.",
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        PasteLinkButton("Paste controller link", draft.origin == null, draft::paste)
        draft.origin?.let {
            Text("Host · $it", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.secondary)
        }
        Button(
            onClick = { controller.connect(draft) }, enabled = !searching && draft.origin != null,
            shapes = ButtonDefaults.shapes(), modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
        ) { Text("Connect", style = MaterialTheme.typography.titleMedium) }
    }
    val error = when {
        draft.invalid -> "Copy the private controller link from the host terminal and paste it here."
        draft.origin != null -> null
        status.state == ControllerState.ERROR -> status.error ?: "Disconnected. Start hosting or paste a controller link."
        else -> null
    }
    error?.let { ClusterError(it) }
    if (searching) Text("Stop the local search before hosting or connecting.", style = MaterialTheme.typography.bodyMedium)
    if (BuildConfig.USE_DEMO_ENGINE) {
        Text("Demo searches stay local. Use Canary or release to search with helpers.",
            style = MaterialTheme.typography.bodyMedium)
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
            onClick = onDismiss, shapes = ButtonDefaults.shapes(),
            modifier = Modifier.heightIn(min = 52.dp),
        ) { Text("Back to Finder", style = MaterialTheme.typography.titleMedium) }
    }
}

@Composable
internal fun ControllerPanel(controller: ControllerSession) {
    val status = controller.status
    val colors = MaterialTheme.colorScheme
    Surface(shape = MaterialTheme.shapes.extraLarge, color = colors.secondaryContainer) {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(status.summary, style = MaterialTheme.typography.titleLarge,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
            status.origin?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
            if (status.waiting) Text("Enable this device or an online helper to continue.")
            ScanCounts(status.total)
        }
    }
    status.error?.let { ClusterError(it) }
    Text("The screen stays awake. Keep the app visible to stay connected. Leaving the app stops distributed searches.",
        style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant)
    InvitationActions(controller)
    DeviceCard {
        DeviceSwitch("This device", status.local, enabled = true, onChange = controller::setLocal)
        Text(if (status.local) "Workers and GPU from Search settings" else "Only helpers scan new seeds",
            style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant)
        ScanCounts(status.device)
    }
    val peers = status.peers
    Text("Helpers · ${peers.count { it.online }} of ${peers.size} online", style = MaterialTheme.typography.titleMedium)
    if (peers.isEmpty()) {
        Text("Invite a device to share the next search.", style = MaterialTheme.typography.bodyMedium,
            color = colors.onSurfaceVariant)
    }
    peers.forEach { peer -> key(peer.id) { PeerCard(controller, peer) } }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun InvitationActions(controller: ControllerSession) {
    val context = LocalContext.current
    val invite = controller.status.invite
    var message by remember(invite?.expiresAt) { mutableStateOf<String?>(null) }
    val pending = controller.invitationPending
    if (invite == null) {
        if (controller.status.peers.size >= 16) {
            Text("All 16 helper slots are in use. Forget a helper to invite another.", style = MaterialTheme.typography.bodyMedium)
            return
        }
        FilledTonalButton(
            onClick = controller::invite, enabled = controller.status.online && !pending,
            modifier = Modifier.fillMaxWidth(), shapes = ButtonDefaults.shapes(),
        ) { Text(if (pending) "Creating link…" else "Invite helper") }
        return
    }
    Column {
        val seconds = ceil((invite.expiresAt - System.currentTimeMillis()) / 1000.0).toLong().coerceAtLeast(0)
        Text("One use · expires in ${seconds / 60}m ${seconds % 60}s", style = MaterialTheme.typography.bodyMedium)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilledTonalButton(
                enabled = !pending && seconds > 0, shapes = ButtonDefaults.shapes(),
                onClick = {
                    val link = controller.invitationToCopy()
                    message = if (link == null) "Link expired." else runCatching {
                        val clip = ClipData.newPlainText("Helper invitation", link)
                        if (Build.VERSION.SDK_INT >= 24) {
                            clip.description.extras = PersistableBundle().apply {
                                // ClipDescription.EXTRA_IS_SENSITIVE is named only on API 33+.
                                putBoolean("android.content.extra.IS_SENSITIVE", true)
                            }
                        }
                        checkNotNull(context.getSystemService(ClipboardManager::class.java)).setPrimaryClip(clip)
                        "Helper link copied"
                    }.getOrDefault("Could not copy the link.")
                },
            ) { Text("Copy helper link") }
            TextButton(onClick = controller::revoke, enabled = !pending) {
                Text(if (pending) "Revoking…" else "Revoke link")
            }
        }
        message?.let { Text(it, style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
    }
}

@Composable
internal fun ScanCounts(metrics: ScanMetrics) {
    val numbers = remember { NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 } }
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp)) {
        for ((label, count) in listOf("Seeds/s" to numbers.format(metrics.rate),
            "Tested" to numbers.format(metrics.tested), "Matches" to numbers.format(metrics.matches))) {
            Column(Modifier.semantics(mergeDescendants = true) {}) {
                Text(label, style = MaterialTheme.typography.labelSmall)
                Text(count, style = MaterialTheme.typography.titleSmall,
                    fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold)
            }
        }
    }
}

@Composable
internal fun ClusterError(message: String) {
    Text(message, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
}
