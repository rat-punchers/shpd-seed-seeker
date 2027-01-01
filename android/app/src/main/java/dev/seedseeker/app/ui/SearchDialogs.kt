// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.BuildConfig
import dev.seedseeker.app.update.UpdateInfo

internal data class TransferFailure(val message: String, val canRetryImport: Boolean = false)

@Composable
internal fun SearchIssue(
    message: String,
    isTransfer: Boolean,
    onDismiss: () -> Unit,
    chooseFile: (() -> Unit)? = null,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = {
            DialogSeal(
                MaterialShapes.SoftBoom, MaterialTheme.colorScheme.errorContainer,
                if (isTransfer) Icons.Filled.Warning else Icons.Filled.Share,
                MaterialTheme.colorScheme.onErrorContainer,
            )
        },
        title = { Text(if (isTransfer) "Results transfer" else "Shared search") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                SelectionContainer { Text(message) }
                if (chooseFile != null) {
                    Text("You can also open a results file exported by Seed Seeker.",
                        color = MaterialTheme.colorScheme.secondary)
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("OK") } },
        dismissButton = {
            if (chooseFile != null) FilledTonalButton(onClick = { onDismiss(); chooseFile() }) { Text("Choose file…") }
        },
    )
}

@Composable
internal fun UpdatePrompt(update: UpdateInfo, onDismiss: () -> Unit, onSkip: () -> Unit) {
    val uriHandler = LocalUriHandler.current
    var blocked by remember(update) { mutableStateOf(false) }
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = {
            DialogSeal(
                MaterialShapes.Sunny, MaterialTheme.colorScheme.tertiaryContainer, Icons.Filled.Star,
                MaterialTheme.colorScheme.onTertiaryContainer, celebrate = true,
            )
        },
        title = { Text("Update available") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Seed Seeker ${update.version} is available on GitHub. You have ${BuildConfig.VERSION_NAME}.")
                if (blocked) {
                    Text("Android couldn’t open the release page. Copy the link to a browser.",
                        color = MaterialTheme.colorScheme.error)
                    SelectionContainer { Text(update.url, style = MaterialTheme.typography.bodySmall) }
                    CopyTextButton("Copy release link", update.url)
                }
            }
        },
        confirmButton = {
            Button(onClick = {
                runCatching { uriHandler.openUri(update.url) }
                    .onSuccess { onDismiss() }.onFailure { blocked = true }
            }) { Text(if (blocked) "Try again" else "Download") }
        },
        dismissButton = {
            TextButton(onClick = { onSkip(); onDismiss() }) { Text("Skip") }
            TextButton(onClick = onDismiss) { Text("Not now") }
        },
    )
}

/** A dialog's headline icon, set on an expressive shape; optionally bursting as it appears. */
@Composable
private fun DialogSeal(
    polygon: androidx.graphics.shapes.RoundedPolygon,
    container: androidx.compose.ui.graphics.Color,
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    tint: androidx.compose.ui.graphics.Color,
    celebrate: Boolean = false,
) {
    var landed by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { landed = true }
    ShapeBackdrop(
        polygon,
        container,
        Modifier
            .size(56.dp)
            .springEntrance(rise = 0f)
            // A short reach keeps the burst inside the dialog's padding.
            .then(if (celebrate) Modifier.celebrate(if (landed) 1 else 0, CelebrationColors, count = 14, reach = 26f) else Modifier),
    ) {
        Icon(icon, contentDescription = null, tint = tint)
    }
}
