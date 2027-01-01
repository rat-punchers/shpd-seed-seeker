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
import androidx.compose.runtime.key
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.retain.RetainedEffect
import androidx.compose.runtime.retain.retain
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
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
    ownsHelper: Boolean = true,
    onDismiss: () -> Unit,
) {
    var control by retain(session) { mutableStateOf(!session.status.helping) }
    val hostLink = remember(session) { HostLink() }
    val hostDraft = remember(session) { HostDraft() }
    fun dismiss() {
        hostLink.take()
        if (controller.status.state == ControllerState.ERROR) controller.disconnect()
        if (ownsHelper) session.close() else session.clearDraft()
        onDismiss()
    }

    // Observe the activity outside the dialog. A real stop can leave the UI
    // composed indefinitely. Do not retain unsubmitted links on rotation.
    val activity = LocalActivity.current
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) {
        if (activity?.isChangingConfigurations != true || (!session.status.helping && !controller.status.active)) dismiss()
    }
    RetainedEffect(session, ownsHelper) {
        onRetire {
            if (controller.status.state == ControllerState.ERROR) controller.disconnect()
            if (ownsHelper) session.close() else session.clearDraft()
        }
    }

    val status = session.status
    if (ownsHelper && status.helping) KeepScreenAwake()
    LaunchedEffect(session) {
        if (!status.helping && controller.status.state != ControllerState.ERROR) controller.poll()
    }
    LaunchedEffect(session, control, status.helping) {
        if (!control && !status.helping) session.refreshDiscovery()
    }
    if (ownsHelper) {
        LaunchedEffect(session, status.helping) {
            while (session.status.helping) {
                delay(1_000)
                session.poll()
            }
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
            Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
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
            key(control, controller.status.active, status.helping) {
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
                            if (ownsHelper) {
                                "The screen stays awake while helping. Closing this panel or leaving the app stops helping. " +
                                    "More workers use more battery."
                            } else {
                                "The screen stays awake while helping. Leaving the app stops helping. " +
                                    "More workers use more battery."
                            },
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
            if (control) {
                ControllerActions(controller, searching, ::dismiss)
            } else if (status.helping) {
                FilledTonalButton(
                    onClick = session::stop,
                    shapes = ButtonDefaults.shapes(),
                    modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp),
                ) { Text("Stop helping", style = MaterialTheme.typography.titleMedium) }
            } else {
                Button(
                    onClick = { session.join() },
                    enabled = !searching && session.canJoin,
                    shapes = ButtonDefaults.shapes(),
                    modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp),
                ) { Text("Join as helper", style = MaterialTheme.typography.titleMedium) }
            }
        }
    }
}

@Composable
internal fun WorkerSlider(label: String, workers: Int, ceiling: Int, onChange: (Int) -> Unit) {
    Column {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(label, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            Text(
                "$workers / $ceiling",
                style = MaterialTheme.typography.titleLarge,
                color = MaterialTheme.colorScheme.tertiary,
                fontWeight = FontWeight.Bold,
            )
        }
        if (ceiling > 1) {
            WorkerShortcuts(workers, ceiling, true, onChange)
            Slider(
                value = workers.toFloat(),
                onValueChange = { onChange(it.roundToInt()) },
                valueRange = 1f..ceiling.toFloat(),
                steps = ceiling - 2,
                modifier = Modifier.semantics {
                    contentDescription = label
                    stateDescription = "$workers of $ceiling cores"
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

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun RolePicker(control: Boolean, onSelect: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(ButtonGroupDefaults.ConnectedSpaceBetween)) {
        for (isController in listOf(true, false)) {
            ToggleButton(
                checked = control == isController,
                onCheckedChange = { onSelect(isController) },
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
