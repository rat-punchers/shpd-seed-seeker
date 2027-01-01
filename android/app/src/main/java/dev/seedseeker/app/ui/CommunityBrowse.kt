// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun CommunityMode(privateHunt: Boolean, choose: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(ButtonGroupDefaults.ConnectedSpaceBetween)) {
        listOf(false, true).forEach { byLink ->
            ToggleButton(
                checked = privateHunt == byLink,
                onCheckedChange = { choose(byLink) },
                shapes = if (byLink) ButtonGroupDefaults.connectedTrailingButtonShapes()
                    else ButtonGroupDefaults.connectedLeadingButtonShapes(),
                colors = ToggleButtonDefaults.toggleButtonColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHighest),
                modifier = Modifier.weight(1f).heightIn(min = 48.dp),
            ) {
                Text(if (byLink) "Share link" else "Public", style = MaterialTheme.typography.titleMedium)
            }
        }
    }
}

@Composable
internal fun LobbyCount(count: Int, active: Boolean, toggle: () -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text("Public searches", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
        if (count > 0) {
            FilterChip(
                selected = active, onClick = toggle, label = { Text("Searching now") },
                leadingIcon = if (active) ({ Icon(Icons.Filled.Check, null, Modifier.size(16.dp)) }) else null,
            )
        }
    }
}
