// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.R
import java.text.NumberFormat

@Composable
internal fun communityButtonColors(waiting: Boolean = false): ButtonColors {
    val colors = MaterialTheme.colorScheme
    return ButtonDefaults.buttonColors(
        containerColor = if (waiting) colors.secondaryContainer else colors.primary,
        contentColor = if (waiting) colors.onSecondaryContainer else colors.onPrimary,
        disabledContainerColor = colors.surfaceContainerHighest,
        disabledContentColor = colors.onSurfaceVariant,
    )
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PublicSearchCard(listing: PublicSearchListing, canJoin: Boolean, onHelp: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Surface(shape = MaterialTheme.shapes.large, color = colors.surfaceContainerHigh) {
        Row(
            Modifier.fillMaxWidth().padding(start = 18.dp, end = 12.dp, top = 14.dp, bottom = 14.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(
                    listing.title, style = MaterialTheme.typography.titleMedium,
                    maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        val accent = if (listing.searching) colors.primary else colors.onSurfaceVariant
                        PulsingDot(accent, Modifier.size(12.dp), active = listing.searching)
                        Text(if (listing.searching) "Searching" else "Waiting",
                            style = MaterialTheme.typography.labelLarge, color = accent)
                    }
                    val total = listing.helpers
                    Text(if (total == 1) "1 helper" else "$total helpers",
                        style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant)
                }
            }
            Button(
                onClick = onHelp, enabled = canJoin, shapes = ButtonDefaults.shapes(),
                contentPadding = PaddingValues(horizontal = 18.dp),
                colors = communityButtonColors(waiting = !listing.searching),
                border = if (canJoin && !listing.searching) BorderStroke(1.dp, colors.secondary) else null,
            ) { Text("Help") }
        }
    }
}

@Composable
internal fun EmptyLobby(modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    Column(
        modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterVertically),
    ) {
        MorphingBackdrop(SeekerShapes.Idle, colors.tertiaryContainer, Modifier.size(80.dp), stepMillis = 2800) {
            Icon(painterResource(R.drawable.ic_group), null, Modifier.size(36.dp), tint = colors.tertiary)
        }
        Text("No public searches yet", style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center,
            modifier = Modifier.semantics { heading() })
        Text(
            "New searches appear here automatically.",
            style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center,
            color = colors.onSurfaceVariant, modifier = Modifier.widthIn(max = 280.dp),
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun JoinInvitationSheet(origin: String, blocked: String?, onConnect: () -> Unit, onCancel: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val isHttp = origin.startsWith("http://", ignoreCase = true)
    val external = origin != CommunityLobby.DEFAULT_ORIGIN
    val warning = when {
        isHttp -> "Unencrypted HTTP host. Use a trusted private network. The host can see your IP address."
        external -> "Third-party host. Connect only if you trust it with your IP address."
        else -> "The host can see your IP address."
    }
    ModalBottomSheet(
        onDismissRequest = onCancel,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = colors.surfaceContainer,
    ) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(start = 24.dp, end = 24.dp, bottom = 24.dp)
                .semantics { liveRegion = LiveRegionMode.Polite },
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("Join this search?", style = MaterialTheme.typography.headlineSmall,
                    modifier = Modifier.semantics { heading() })
                Text(origin, style = MaterialTheme.typography.bodyLarge, fontFamily = FontFamily.Monospace,
                    color = colors.onSurface)
            }
            Surface(
                shape = MaterialTheme.shapes.medium,
                color = if (external) colors.tertiaryContainer else colors.secondaryContainer,
                contentColor = if (external) colors.onTertiaryContainer else colors.onSecondaryContainer,
            ) {
                Row(Modifier.fillMaxWidth().padding(14.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Icon(if (external) Icons.Filled.Warning else Icons.Filled.Info, null, Modifier.size(20.dp),
                        tint = if (external) colors.tertiary else colors.secondary)
                    Text(warning, style = MaterialTheme.typography.bodyMedium)
                }
            }
            if (blocked != null) Text(blocked, style = MaterialTheme.typography.bodyMedium, color = colors.onSurface)
            val stack = LocalDensity.current.fontScale > 1.3f
            FlowRow(
                Modifier.fillMaxWidth(), maxItemsInEachRow = if (stack) 1 else 2,
                horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                val button = Modifier.weight(1f).heightIn(min = 52.dp)
                val padding = PaddingValues(horizontal = 12.dp, vertical = 10.dp)
                OutlinedButton(
                    onClick = onCancel, modifier = button, shapes = ButtonDefaults.shapes(), contentPadding = padding,
                    colors = ButtonDefaults.outlinedButtonColors(contentColor = colors.onSurface),
                    border = BorderStroke(1.5.dp, colors.onSurfaceVariant),
                ) { Text("Cancel", style = MaterialTheme.typography.titleMedium) }
                Button(
                    onClick = onConnect, enabled = blocked == null, modifier = button, colors = communityButtonColors(),
                    shapes = ButtonDefaults.shapes(), contentPadding = padding,
                ) { Text("Connect", style = MaterialTheme.typography.titleMedium) }
            }
        }
    }
}

@Composable
internal fun CommunityNoticeCard(text: String, error: Boolean, onRetry: (() -> Unit)? = null) {
    val container = if (error) MaterialTheme.colorScheme.errorContainer else MaterialTheme.colorScheme.secondaryContainer
    val content = if (error) MaterialTheme.colorScheme.onErrorContainer else MaterialTheme.colorScheme.onSecondaryContainer
    Surface(
        shape = MaterialTheme.shapes.large,
        color = container,
        modifier = Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite },
    ) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, color = content)
            if (onRetry != null) {
                TextButton(onClick = onRetry) { Text("Retry", color = content) }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ActiveHelperCard(session: HelperSession) {
    val status = session.status
    val stateLabel = when (status.state) {
        HelperState.CONNECTING -> "Connecting…"
        HelperState.READY -> "Ready for searches"
        HelperState.SEARCHING -> "Searching"
        HelperState.DISABLED -> "Disabled by controller"
        HelperState.RECONNECTING -> "Reconnecting…"
        HelperState.IDLE, HelperState.ERROR -> ""
    }
    val numbers = remember { NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 } }
    Surface(shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.surfaceContainerHighest) {
        Column(Modifier.fillMaxWidth().padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                MorphingBackdrop(
                    SeekerShapes.Busy,
                    MaterialTheme.colorScheme.primaryContainer,
                    Modifier.size(48.dp),
                    turning = status.state == HelperState.SEARCHING,
                ) { Icon(Icons.Filled.Share, contentDescription = null, tint = MaterialTheme.colorScheme.primary) }
                Column(Modifier.weight(1f)) {
                    Text(status.name.ifBlank { session.name }, style = MaterialTheme.typography.titleLarge)
                    Text(
                        stateLabel,
                        style = MaterialTheme.typography.titleMedium,
                        color = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }
            }
            session.origin?.let { host ->
                Text("Host · $host", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.secondary)
            }
            WorkerMeter(status.active, status.capacity)
            CommunityMetricRow("Rate", "${numbers.format(status.rate)} seeds/s")
            CommunityMetricRow("Tested seeds", numbers.format(status.tested))
            CommunityMetricRow("Matches sent", numbers.format(status.matches))
            CommunityMetricRow("Active workers", "${status.active} active · ${status.workers} assigned · ${status.capacity} max")
            status.error?.let { err ->
                Text(err, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
            }
            Text(
                "Helping continues with the screen locked. Stop here or from the notification.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun CommunityMetricRow(label: String, value: String) {
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Text(label, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(value, style = MaterialTheme.typography.bodyMedium, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold)
    }
}
