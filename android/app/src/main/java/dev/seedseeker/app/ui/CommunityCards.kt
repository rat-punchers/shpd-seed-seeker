// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipboardManager
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.text.NumberFormat

@Composable
internal fun CommunityIntroCard(count: Int, loading: Boolean, failed: Boolean) {
    Beacon(
        "Help a hunt", "Lend spare cores to other players. No account needed. Stop anytime.",
        night = false, scene = Scene.CAMP,
        eyebrow = when {
            loading -> "LOOKING FOR HUNTS"
            failed -> "LOBBY UNAVAILABLE"
            count == 0 -> null
            count == 1 -> "1 PUBLIC HUNT"
            else -> "$count PUBLIC HUNTS"
        },
    )
}

@Composable
internal fun HelperControlsCard(session: HelperSession) {
    var expanded by remember { mutableStateOf(false) }
    Surface(shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.surfaceContainerHigh) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(session.name.ifBlank { "Name this device" }, style = MaterialTheme.typography.titleMedium)
                    Text("${session.capacity} of ${session.ceiling} CPU workers", style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.secondary)
                }
                TextButton(onClick = { expanded = !expanded }, enabled = session.validName) {
                    Text(if (expanded) "Done" else "Adjust")
                }
            }
            if (!expanded && session.validName) return@Column
            OutlinedTextField(
                value = session.name,
                onValueChange = { session.name = it },
                label = { Text("Device name") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
                isError = !session.validName,
                supportingText = if (session.validName) null else ({ Text("Use 1–40 characters on one line.") }),
            )
            WorkerSlider("CPU workers", session.capacity, session.ceiling) { session.capacity = it }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PublicSearchCard(listing: PublicSearchListing, canJoin: Boolean, onHelp: () -> Unit) {
    Surface(shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.surfaceContainerLow) {
        Row(
            Modifier.fillMaxWidth().padding(16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    listing.title,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    StatusPill(
                        text = if (listing.searching) "Searching" else "Waiting",
                        container = if (listing.searching) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceContainerHighest,
                        content = if (listing.searching) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    StatusPill(text = "${listing.helpers} ${if (listing.helpers == 1) "helper" else "helpers"}")
                }
            }
            FilledTonalButton(onClick = onHelp, enabled = canJoin, shapes = ButtonDefaults.shapes()) {
                Text("Help")
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun EmptyLobbyCard(onInvite: () -> Unit) {
    Surface(onClick = onInvite, shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.surfaceContainerLow) {
        Row(
            Modifier.fillMaxWidth().padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ShapeBackdrop(MaterialShapes.Clover4Leaf, MaterialTheme.colorScheme.secondaryContainer, Modifier.size(38.dp)) {
                Icon(Icons.Filled.Share, contentDescription = null, tint = MaterialTheme.colorScheme.onSecondaryContainer)
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("No public hunts yet", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                Text("Use a link or QR code", style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.secondary)
            }
            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = MaterialTheme.colorScheme.secondary)
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PendingShareLinkCard(origin: String, canJoin: Boolean, onConnect: () -> Unit, onCancel: () -> Unit) {
    val isHttp = origin.startsWith("http://", ignoreCase = true)
    val isThirdParty = origin != CommunityLobby.DEFAULT_ORIGIN
    val container = if (isHttp || isThirdParty) MaterialTheme.colorScheme.tertiaryContainer else MaterialTheme.colorScheme.secondaryContainer
    val content = if (isHttp || isThirdParty) MaterialTheme.colorScheme.onTertiaryContainer else MaterialTheme.colorScheme.onSecondaryContainer
    val warning = when {
        isHttp -> "Unencrypted HTTP host (not ${CommunityLobby.DEFAULT_ORIGIN}). Only connect on a private network you trust — connecting shares your IP address."
        isThirdParty -> "Third-party host (not ${CommunityLobby.DEFAULT_ORIGIN}). Only connect if you trust this host — connecting shares your IP address."
        else -> "Review the host above before connecting."
    }
    Surface(
        shape = MaterialTheme.shapes.extraLarge,
        color = container,
        modifier = Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite },
    ) {
        Column(Modifier.fillMaxWidth().padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text("Confirm share link", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold, color = content)
            Text("Host · $origin", style = MaterialTheme.typography.bodyMedium, fontFamily = FontFamily.Monospace, color = content)
            Text(warning, style = MaterialTheme.typography.bodySmall, color = content)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = onCancel, shapes = ButtonDefaults.shapes(), modifier = Modifier.weight(1f),
                    colors = ButtonDefaults.outlinedButtonColors(contentColor = content)) { Text("Cancel") }
                Button(onClick = onConnect, enabled = canJoin, shapes = ButtonDefaults.shapes(), modifier = Modifier.weight(1f)) { Text("Connect") }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ShareLinkCard(pendingOrigin: String?, error: String?, onPaste: (String?) -> Unit, onScanQr: () -> Unit) {
    val context = LocalContext.current
    Surface(shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.surfaceContainerLow) {
        Column(Modifier.fillMaxWidth().padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(if (pendingOrigin == null) "Join by link" else "Use another invitation", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Text(
                "Paste a helper link or scan a QR code. Only the host origin is shown before you confirm.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            error?.let { msg ->
                Text(msg, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalButton(
                    onClick = {
                        val pasted = runCatching {
                            val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip
                            val item = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)
                            item?.text?.toString() ?: item?.uri?.toString()
                        }.getOrNull()
                        onPaste(pasted)
                    },
                    shapes = ButtonDefaults.shapes(),
                    modifier = Modifier.weight(1f),
                ) { Text(if (pendingOrigin == null) "Paste link" else "Paste different") }
                FilledTonalButton(onClick = onScanQr, shapes = ButtonDefaults.shapes(), modifier = Modifier.weight(1f)) { Text("Scan QR") }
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
