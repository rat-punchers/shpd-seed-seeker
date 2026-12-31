// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.retain.RetainedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.LifecycleStartEffect
import kotlinx.coroutines.delay

// Install above Finder. Opening settings or scouting a match must keep the controller alive.
@Composable
internal fun ControllerLifecycle(controller: ControllerSession) {
    val activity = LocalActivity.current
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) {
        if (activity?.isChangingConfigurations != true) controller.disconnect()
    }
    RetainedEffect(controller) { onRetire { controller.disconnect() } }
    val active = controller.status.active
    if (active) KeepScreenAwake()
    LaunchedEffect(controller, active) {
        while (controller.status.active) {
            delay(1_000)
            if (controller.status.active) controller.poll()
        }
    }
}

// Install above top-level screens so switching tabs keeps an active helper alive.
@Composable
internal fun HelperLifecycle(helper: HelperSession) {
    val activity = LocalActivity.current
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) {
        if (activity?.isChangingConfigurations != true) {
            if (helper.status.helping) helper.stop() else helper.clearDraft()
        }
    }
    RetainedEffect(helper) { onRetire { helper.close() } }
    val helping = helper.status.helping
    if (helping) KeepScreenAwake()
    LaunchedEffect(helper, helping) {
        while (helper.status.helping) {
            delay(1_000)
            if (helper.status.helping) helper.poll()
        }
    }
}

@Composable
internal fun KeepScreenAwake() {
    val view = LocalView.current
    LifecycleStartEffect(view) {
        val previous = view.keepScreenOn
        view.keepScreenOn = true
        onStopOrDispose { view.keepScreenOn = previous }
    }
}

internal val ControllerStatus.summary: String
    get() = when {
        state == ControllerState.CONNECTING -> if (hosting) "Starting host…" else "Connecting…"
        state == ControllerState.RECONNECTING -> "Reconnecting…"
        state == ControllerState.ERROR -> "Disconnected"
        waiting -> "Waiting for workers"
        searching -> "Distributed search"
        hosting && online -> "Hosting cluster"
        else -> "Connected"
    }

internal val ControllerStatus.entrySummary: String
    get() {
        if (!online || waiting) return summary
        val connected = peers.count { it.online }
        val noun = if (connected == 1) "helper" else "helpers"
        return "$summary · $connected $noun"
    }

@Composable
internal fun ControllerEntry(controller: ControllerSession, onOpen: () -> Unit) {
    val status = controller.status
    if (status.state == ControllerState.IDLE) return
    val colors = MaterialTheme.colorScheme
    Surface(
        onClick = onOpen,
        color = when {
            !status.active -> colors.errorContainer
            status.waiting -> colors.tertiaryContainer
            else -> colors.secondaryContainer
        },
        shape = MaterialTheme.shapes.large,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 2.dp),
    ) {
        Row(
            Modifier.heightIn(min = 48.dp).padding(horizontal = 12.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(Icons.Filled.Share, contentDescription = null, modifier = Modifier.size(18.dp))
            Text("Environments", style = MaterialTheme.typography.labelLarge)
            Text(status.entrySummary, Modifier.weight(1f), style = MaterialTheme.typography.bodySmall,
                maxLines = 2, overflow = TextOverflow.Ellipsis)
            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, contentDescription = null)
        }
    }
}
