// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipboardManager
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.retain.RetainedEffect
import androidx.compose.runtime.retain.retain
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import java.text.NumberFormat
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

// Keep the live native session across activity recreation, never in saved state.
@Composable
internal fun retainHelperPanel() = retain { mutableStateOf<HelperSession?>(null) }

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun EnvironmentsSheet(
    session: HelperSession,
    controller: ControllerSession,
    searching: Boolean,
    onDismiss: () -> Unit,
) {
    var control by retain(session) { mutableStateOf(true) }
    val hostLink = remember(session) { HostLink() }
    val hostDraft = remember(session) {
        val (host, port) = controller.suggestHost()
        HostDraft(host, port)
    }
    fun dismiss() {
        hostLink.take()
        if (controller.status.state == ControllerState.ERROR) controller.disconnect()
        session.close()
        onDismiss()
    }

    // Observe the activity outside the dialog. A real stop can leave the UI
    // composed indefinitely. Do not retain unsubmitted links on rotation.
    val activity = LocalActivity.current
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) {
        if (activity?.isChangingConfigurations != true || (!session.status.helping && !controller.status.active)) dismiss()
    }
    RetainedEffect(session) {
        onRetire {
            if (controller.status.state == ControllerState.ERROR) controller.disconnect()
            session.close()
        }
    }

    val status = session.status
    if (status.helping) KeepScreenAwake()
    LaunchedEffect(session) {
        if (!status.helping && controller.status.state != ControllerState.ERROR) controller.poll()
    }
    LaunchedEffect(session, status.helping) {
        while (session.status.helping) {
            delay(1_000)
            session.poll()
        }
    }

    ModalBottomSheet(
        onDismissRequest = ::dismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        sheetGesturesEnabled = false,
        dragHandle = null,
        containerColor = MaterialTheme.colorScheme.surfaceContainer,
    ) {
        Column(
            Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 20.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                ShapeBackdrop(MaterialShapes.Cookie6Sided, MaterialTheme.colorScheme.primaryContainer, Modifier.size(44.dp)) {
                    Icon(Icons.Filled.Share, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                }
                Text("Environments", Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
                IconButton(onClick = ::dismiss, shapes = IconButtonDefaults.shapes()) {
                    Icon(Icons.Filled.Close, contentDescription = "Close")
                }
            }
            Column(
                Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                if (!controller.status.active && !status.helping) {
                    RolePicker(control) { next ->
                        if (control != next) {
                            session.stop()
                            if (controller.status.state == ControllerState.ERROR) controller.disconnect()
                            hostLink.take()
                            control = next
                        }
                    }
                }
                if (control) {
                    if (controller.status.active) ControllerPanel(controller)
                    else ConnectPanel(controller, hostDraft, hostLink, searching)
                } else {
                    if (status.helping) {
                        HelperProgress(status)
                        HelperDestination(session)
                    } else {
                        PairHelper(session, searching)
                    }
                    Text(
                        "The screen stays awake while helping. Closing this panel or leaving the app stops helping. " +
                            "More workers use more battery.",
                        style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            if (control) {
                ControllerActions(controller, searching, ::dismiss)
            } else if (status.helping) {
                FilledTonalButton(
                    onClick = session::stop, shapes = ButtonDefaults.shapes(),
                    modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp),
                ) { Text("Stop helping", style = MaterialTheme.typography.titleMedium) }
            } else {
                Button(
                    onClick = session::join, enabled = !searching && session.canJoin, shapes = ButtonDefaults.shapes(),
                    modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp),
                ) { Text("Join as helper", style = MaterialTheme.typography.titleMedium) }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun PairHelper(session: HelperSession, searching: Boolean) {
    Text("Ask the controller for a one-time helper link. Paste the original link here without opening it first.",
        style = MaterialTheme.typography.bodyMedium)
    Text("Only join a trusted host on your LAN or tailnet. Find controls the search and receives matches.",
        style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.tertiary)
    PasteLinkButton("Paste helper link", session.origin == null, session::paste)
    HelperDestination(session)
    if (searching) Text("Stop the local search before joining.", style = MaterialTheme.typography.bodyMedium)
    OutlinedTextField(
        value = session.name, onValueChange = { session.name = it },
        label = { Text("Device name") }, singleLine = true, modifier = Modifier.fillMaxWidth(),
        isError = !session.validName,
        supportingText = if (session.validName) null else ({ Text("Use 1–40 characters on one line.") }),
    )
    WorkerSlider("Worker limit", session.capacity, session.ceiling) { session.capacity = it }
}

@Composable
internal fun WorkerSlider(label: String, workers: Int, ceiling: Int, onChange: (Int) -> Unit) {
    Column {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(label, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            Text("${workers} / ${ceiling}", style = MaterialTheme.typography.titleLarge,
                color = MaterialTheme.colorScheme.tertiary, fontWeight = FontWeight.Bold)
        }
        if (ceiling > 1) {
            Slider(
                value = workers.toFloat(), onValueChange = { onChange(it.roundToInt()) },
                valueRange = 1f..ceiling.toFloat(), steps = ceiling - 2,
                modifier = Modifier.semantics {
                    contentDescription = label
                    stateDescription = "${workers} of ${ceiling} cores"
                },
            )
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PasteLinkButton(label: String, empty: Boolean, paste: (String?) -> Unit) {
    val context = LocalContext.current
    FilledTonalButton(
        onClick = {
            // Only read text or a literal URI on a tap. Never open a clipboard URI.
            val text = runCatching {
                val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip
                val item = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)
                item?.text?.toString() ?: item?.uri?.toString()
            }.getOrNull()
            paste(text)
        },
        shapes = ButtonDefaults.shapes(),
        modifier = Modifier.fillMaxWidth(),
    ) { Text(if (empty) label else "Paste a different link") }
}

@Composable
private fun HelperDestination(session: HelperSession) {
    session.origin?.let { host ->
        Text("Host · $host", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.secondary)
    }
    val status = session.status
    if (status.error != null || status.state == HelperState.ERROR) {
        Text(status.error ?: "Unable to join. Paste a new helper link.",
            style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
    }
}

@Composable
private fun HelperProgress(status: HelperStatus) {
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
            Text(label, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
            Text("Workers · ${status.active} active · ${status.workers} assigned · ${status.capacity} max",
                style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            HorizontalDivider()
            HelperMetric("Tested", numbers.format(status.tested))
            HelperMetric("Matches", numbers.format(status.matches))
            HelperMetric("Seeds/s", numbers.format(status.rate))
        }
    }
}

@Composable
private fun HelperMetric(label: String, value: String) {
    FlowRow(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {},
        horizontalArrangement = Arrangement.SpaceBetween) {
        Text(label, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(value, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun RolePicker(control: Boolean, onSelect: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(ButtonGroupDefaults.ConnectedSpaceBetween)) {
        for (isController in listOf(true, false)) {
            ToggleButton(
                checked = control == isController, onCheckedChange = { onSelect(isController) },
                shapes = if (isController) ButtonGroupDefaults.connectedLeadingButtonShapes()
                    else ButtonGroupDefaults.connectedTrailingButtonShapes(),
                colors = ToggleButtonDefaults.toggleButtonColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHighest),
                modifier = Modifier.weight(1f).heightIn(min = 48.dp),
            ) {
                Text(if (isController) "Control" else "Help", style = MaterialTheme.typography.titleMedium)
            }
        }
    }
}
