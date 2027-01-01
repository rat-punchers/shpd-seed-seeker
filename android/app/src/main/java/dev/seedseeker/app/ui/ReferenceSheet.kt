// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipData
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.toClipEntry
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Feedback also works on releases that predate Android 13's clipboard overlay. */
@Composable
internal fun CopyTextButton(label: String, value: String) {
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    var feedback by remember(value) { mutableStateOf<String?>(null) }
    LaunchedEffect(feedback) {
        if (feedback != null) { delay(1800); feedback = null }
    }
    TextButton(onClick = {
        scope.launch {
            feedback = try {
                clipboard.setClipEntry(ClipData.newPlainText(label, value).toClipEntry())
                "Copied"
            } catch (_: SecurityException) {
                "Copy blocked"
            }
        }
    }) {
        Text(feedback ?: label, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
    }
}

/** Keep the attribution page in place and paginate the long license by paragraph. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun LicenseReader(license: String, onDismiss: () -> Unit) {
    var query by rememberSaveable { mutableStateOf("") }
    val paragraphs = remember(license) { license.split(Regex("\\r?\\n\\s*\\r?\\n")) }
    val matches = remember(query, paragraphs) {
        if (query.isBlank()) paragraphs
        else paragraphs.filter { it.replace('\n', ' ').contains(query.trim(), ignoreCase = true) }
    }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.fillMaxWidth().fillMaxHeight(.92f).navigationBarsPadding().padding(horizontal = 20.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("GNU GPL v3", Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
                CopyTextButton("Copy license", license)
                IconButton(onClick = onDismiss) { Icon(Icons.Filled.Close, "Close license") }
            }
            OutlinedTextField(
                value = query, onValueChange = { query = it }, modifier = Modifier.fillMaxWidth(),
                singleLine = true, shape = MaterialTheme.shapes.large, label = { Text("Find in license") },
                leadingIcon = { Icon(Icons.Filled.Search, null) },
                trailingIcon = {
                    if (query.isNotBlank()) IconButton(onClick = { query = "" }) { Icon(Icons.Filled.Close, "Clear search") }
                },
            )
            if (query.isNotBlank()) {
                Text(
                    if (matches.isEmpty()) "No matching paragraphs" else "${matches.size} matching paragraph${if (matches.size == 1) "" else "s"}",
                    style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.padding(top = 12.dp).semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
            key(query) {
                LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(vertical = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(matches) { paragraph ->
                        SelectionContainer {
                            Text(paragraph, style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace,
                                color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        }
    }
}
