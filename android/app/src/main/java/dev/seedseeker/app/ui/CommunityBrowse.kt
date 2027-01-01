// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipboardManager
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.seedseeker.app.R
import dev.seedseeker.app.ui.theme.RegionPrison

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun CommunityBar(
    session: HelperSession,
    onSettings: () -> Unit,
    onEnvironments: () -> Unit,
    onRefresh: () -> Unit,
    refreshing: Boolean,
) {
    val count = session.capacity
    val workers = if (count == 1) "1 worker" else "$count workers"
    BoxWithConstraints {
        val compact = maxWidth < 340.dp || LocalDensity.current.fontScale > 1.2f
        TopAppBar(
            title = {
                Text("Community", fontWeight = FontWeight.ExtraBold, maxLines = 1,
                    autoSize = TextAutoSize.StepBased(16.sp, 26.sp))
            },
            actions = {
                if (session.status.helping) {
                    FilledTonalIconButton(onClick = onEnvironments) {
                        Icon(Icons.Filled.Share, "Environments")
                    }
                } else {
                    if (compact) {
                        FilledTonalIconButton(
                            onClick = onSettings,
                            modifier = Modifier.semantics { stateDescription = workers },
                        ) { Icon(Icons.Filled.Settings, "Helper settings") }
                    } else {
                        FilledTonalButton(
                            onClick = onSettings,
                            shapes = ButtonDefaults.shapes(),
                            contentPadding = PaddingValues(start = 14.dp, end = 8.dp),
                            modifier = Modifier.semantics { onClick(label = "Adjust helper settings", action = null) },
                        ) {
                            Text(workers, Modifier.popOnChange(count))
                            Spacer(Modifier.width(4.dp))
                            Icon(Icons.Filled.KeyboardArrowDown, null, Modifier.size(20.dp))
                        }
                    }
                    IconButton(onClick = onRefresh, enabled = !refreshing, shapes = IconButtonDefaults.shapes()) {
                        Icon(Icons.Filled.Refresh, "Refresh")
                    }
                }
            },
            colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
        )
    }
}

/** An invitation and a local network are different ways to join. Neither starts work on a tap. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun CommunityActions(onPaste: (String?) -> Unit, onScan: () -> Unit, onEnvironments: () -> Unit) {
    val context = LocalContext.current
    val colors = MaterialTheme.colorScheme
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            InvitationButton("Paste link", R.drawable.ic_link, colors.primary, colors.onPrimary, true) {
                // Read only on a deliberate tap. Never resolve a clipboard URI.
                onPaste(runCatching {
                    val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip
                    val item = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)
                    item?.text?.toString() ?: item?.uri?.toString()
                }.getOrNull())
            }
            InvitationButton("Scan QR", R.drawable.ic_scan_qr, RegionPrison, colors.surfaceContainerLowest, false, onScan)
        }
        val interaction = remember { MutableInteractionSource() }
        Surface(
            onClick = onEnvironments,
            shape = RoundedCornerShape(6.dp, 6.dp, 28.dp, 28.dp),
            color = colors.surfaceContainerHighest,
            interactionSource = interaction,
            modifier = Modifier.fillMaxWidth().pressScale(interaction, pressed = 0.97f),
        ) {
            Row(
                Modifier.padding(horizontal = 16.dp, vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Icon(Icons.Filled.Share, null, tint = colors.secondary)
                Column(Modifier.weight(1f)) {
                    Text("Environments", style = MaterialTheme.typography.titleMedium)
                    Text("Host or join on your network", style = MaterialTheme.typography.bodyMedium, color = colors.onSurfaceVariant)
                }
                Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = colors.onSurfaceVariant)
            }
        }
    }
}

@Composable
private fun RowScope.InvitationButton(
    label: String, icon: Int, background: Color, content: Color, leading: Boolean, onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val corner by animateDpAsState(
        if (pressed) 24.dp else 6.dp, MaterialTheme.motionScheme.fastSpatialSpec(), label = "invitation-corner",
    )
    Surface(
        onClick = onClick, color = background, contentColor = content, interactionSource = interaction,
        shape = RoundedCornerShape(
            topStart = if (leading) 28.dp else corner, topEnd = if (leading) corner else 28.dp,
            bottomStart = corner, bottomEnd = corner,
        ),
        modifier = Modifier.weight(1f).fillMaxHeight().pressScale(interaction, pressed = 0.96f)
            .semantics { role = Role.Button },
    ) {
        Column(
            Modifier.padding(horizontal = 8.dp, vertical = 16.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
        ) {
            Icon(painterResource(icon), null, Modifier.size(32.dp))
            Text(label, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun HelperSettingsSheet(session: HelperSession, onDismiss: () -> Unit) {
    var name by remember { mutableStateOf(session.name) }
    var capacity by remember { mutableIntStateOf(session.capacity) }
    val valid = validDeviceName(name)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 24.dp, end = 24.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text("Helper settings", style = MaterialTheme.typography.headlineSmall, modifier = Modifier.semantics { heading() })
            OutlinedTextField(
                name, onValueChange = { name = it }, label = { Text("Device name") }, singleLine = true,
                modifier = Modifier.fillMaxWidth(), isError = !valid,
                supportingText = { Text(if (valid) "The host sees this name." else "Use 1–40 characters on one line.") },
            )
            WorkerSlider("CPU workers", capacity, session.ceiling) { capacity = it }
            Button(
                onClick = {
                    session.name = name.trim()
                    session.capacity = capacity
                    onDismiss()
                },
                enabled = valid, shapes = ButtonDefaults.shapes(), colors = communityButtonColors(),
                modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp),
            ) { Text("Done", style = MaterialTheme.typography.titleMedium) }
        }
    }
}

@Composable
internal fun LobbyFilter(active: Boolean, toggle: () -> Unit) {
    FlowRow(
        Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween,
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        Text("Public searches", style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
        FilterChip(
            selected = active, onClick = toggle, label = { Text("Searching now") },
            border = BorderStroke(1.dp, if (active) MaterialTheme.colorScheme.secondary else MaterialTheme.colorScheme.onSurfaceVariant),
            leadingIcon = if (active) ({ Icon(Icons.Filled.Check, null, Modifier.size(16.dp)) }) else null,
        )
    }
}
