// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp

@Composable
internal fun DeviceCard(content: @Composable ColumnScope.() -> Unit) {
    Surface(shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.surfaceContainerHighest) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp), content = content)
    }
}

@Composable
internal fun DeviceSwitch(name: String, checked: Boolean, enabled: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().toggleable(checked, enabled, Role.Switch, onValueChange = onChange).heightIn(min = 48.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(name, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
        Switch(checked, onCheckedChange = null, enabled = enabled)
    }
}

@Composable
internal fun PeerCard(controller: ControllerSession, peer: ClusterPeer) {
    var editing by remember { mutableStateOf(false) }
    val online = controller.status.online
    DeviceCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) {
                DeviceSwitch(peer.name, peer.enabled, online && !peer.updating) {
                    controller.configure(peer.id, peer.name, peer.workers, it)
                }
            }
            if (!editing) {
                IconButton(onClick = { editing = true }, enabled = online) {
                    Icon(Icons.Filled.Edit, contentDescription = "Edit ${peer.name}")
                }
            }
        }
        val connection = when {
            peer.updating -> "Updating…"
            peer.online -> "Online"
            else -> "Offline"
        }
        Text("$connection · ${peer.kind} · ${peer.active} active · ${peer.workers} / ${peer.capacity} workers",
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        WorkerMeter(peer.active, peer.capacity)
        ScanCounts(peer.metrics)
        peer.error?.let { ClusterError(it) }
        if (editing) PeerEditor(controller, peer) { editing = false }
    }
}

@Composable
private fun PeerEditor(controller: ControllerSession, peer: ClusterPeer, close: () -> Unit) {
    // Roster polls update counters every second. Keep edits until Save or Cancel.
    var name by remember { mutableStateOf(peer.name) }
    var workers by remember { mutableIntStateOf(peer.workers) }
    var forget by remember { mutableStateOf(false) }
    val online = controller.status.online
    val editor = remember { BringIntoViewRequester() }
    LaunchedEffect(editor) { editor.bringIntoView() }
    Column(Modifier.bringIntoViewRequester(editor), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        HorizontalDivider(Modifier.padding(vertical = 4.dp))
        if (forget) {
            Text("Forget ${peer.name}? It will be removed from the roster until it joins again.")
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                TextButton(onClick = { forget = false }) { Text("Cancel") }
                TextButton(enabled = online, onClick = {
                    controller.forget(peer.id)
                    close()
                }) { Text("Forget", color = MaterialTheme.colorScheme.error) }
            }
        } else {
            OutlinedTextField(
                value = name, onValueChange = { name = it }, singleLine = true, modifier = Modifier.fillMaxWidth(),
                label = { Text("Device name") }, isError = !validDeviceName(name),
                supportingText = if (validDeviceName(name)) null else ({ Text("Use 1–40 characters on one line.") }),
            )
            WorkerSlider("Workers", workers, peer.capacity) { workers = it }
            FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                TextButton(enabled = online, onClick = { forget = true }) {
                    Text("Forget…", color = MaterialTheme.colorScheme.error)
                }
                TextButton(onClick = close) { Text("Cancel") }
                FilledTonalButton(
                    enabled = online && validDeviceName(name) && workers in 1..peer.capacity,
                    onClick = {
                        controller.configure(peer.id, name, workers)
                        close()
                    },
                ) { Text("Save") }
            }
        }
    }
}
