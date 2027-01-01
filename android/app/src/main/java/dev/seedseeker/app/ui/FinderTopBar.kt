// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.foundation.Canvas
import androidx.compose.material3.LocalContentColor
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun FinderTopBar(
    locked: Boolean,
    hasQuery: Boolean,
    canExportResults: Boolean,
    canClearResults: Boolean,
    onPresets: () -> Unit,
    onSettings: () -> Unit,
    onAbout: () -> Unit,
    openEnvironments: () -> Unit,
    onShareQuery: () -> Unit,
    onCopyQuery: () -> Boolean,
    onExportResults: () -> Unit,
    onImportResults: () -> Unit,
    onImportClipboard: () -> Unit,
    onClearResults: () -> Unit,
) {
    var confirmClear by remember { mutableStateOf(false) }
    var showOverflowMenu by remember { mutableStateOf(false) }
    // Copy search confirms in place on the menu button, as seed copies do.
    var searchCopied by remember { mutableStateOf(false) }
    LaunchedEffect(searchCopied) {
        if (searchCopied) {
            delay(1600)
            searchCopied = false
        }
    }
    BoxWithConstraints {
        val compact = maxWidth < 380.dp || LocalDensity.current.fontScale > 1.15f
        TopAppBar(
            title = {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    BrandMark(Modifier.size(32.dp))
                    Spacer(Modifier.width(10.dp))
                    Text("Seed Seeker", fontWeight = FontWeight.ExtraBold, maxLines = 1, autoSize = TextAutoSize.StepBased(12.sp, 22.sp))
                }
            },
            actions = {
                if (compact) {
                    FilledTonalIconButton(onClick = onPresets, enabled = !locked) {
                        Icon(Icons.Filled.Star, "Presets")
                    }
                } else {
                    val presetInteraction = remember { MutableInteractionSource() }
                    FilledTonalButton(
                        onClick = onPresets,
                        enabled = !locked,
                        shapes = ButtonDefaults.shapes(),
                        interactionSource = presetInteraction,
                        contentPadding = PaddingValues(start = 10.dp, end = 14.dp),
                        modifier = Modifier.height(36.dp).pressScale(presetInteraction),
                    ) {
                        Icon(Icons.Filled.Star, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Presets")
                    }
                }
                IconButton(onClick = onSettings, shapes = IconButtonDefaults.shapes()) {
                    Icon(Icons.Filled.Settings, contentDescription = "Settings")
                }
                Box {
                    IconButton(onClick = { showOverflowMenu = true }, shapes = IconButtonDefaults.shapes()) {
                        AnimatedContent(targetState = searchCopied, label = "search-copied") { done ->
                            if (done) {
                                Icon(Icons.Filled.Check, contentDescription = "Search copied", tint = MaterialTheme.colorScheme.primary)
                            } else {
                                Icon(Icons.Filled.MoreVert, contentDescription = "More options")
                            }
                        }
                    }
                    DropdownMenu(
                        expanded = showOverflowMenu,
                        onDismissRequest = { showOverflowMenu = false },
                        shape = MaterialTheme.shapes.large,
                    ) {
                        DropdownMenuItem(
                            text = { Text("Environments") },
                            leadingIcon = { Icon(Icons.Filled.Share, contentDescription = null) },
                            onClick = {
                                showOverflowMenu = false
                                openEnvironments()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text("About & licenses") },
                            leadingIcon = { Icon(Icons.Filled.Info, contentDescription = null) },
                            onClick = {
                                showOverflowMenu = false
                                onAbout()
                            },
                        )
                        HorizontalDivider(Modifier.padding(vertical = 4.dp))
                        DropdownMenuItem(
                            text = { Text("Share search…") },
                            leadingIcon = { Icon(Icons.AutoMirrored.Filled.Send, null) },
                            enabled = hasQuery,
                            onClick = {
                                showOverflowMenu = false
                                onShareQuery()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text("Copy search") },
                            leadingIcon = { DocumentGlyph(copy = true) },
                            enabled = hasQuery,
                            onClick = {
                                showOverflowMenu = false
                                searchCopied = onCopyQuery()
                            },
                        )
                        HorizontalDivider(Modifier.padding(vertical = 4.dp))
                        DropdownMenuItem(
                            text = { Text("Import results…") },
                            leadingIcon = { DocumentGlyph(importing = true) },
                            enabled = !locked,
                            onClick = {
                                showOverflowMenu = false
                                onImportResults()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text("Import from clipboard") },
                            leadingIcon = { DocumentGlyph(clipboard = true) },
                            enabled = !locked,
                            onClick = {
                                showOverflowMenu = false
                                onImportClipboard()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text("Export results…") },
                            leadingIcon = { DocumentGlyph() },
                            enabled = !locked && canExportResults,
                            onClick = {
                                showOverflowMenu = false
                                onExportResults()
                            },
                        )
                        HorizontalDivider(Modifier.padding(vertical = 4.dp))
                        DropdownMenuItem(
                            text = { Text("Clear results") },
                            leadingIcon = { Icon(Icons.Filled.Delete, null) },
                            enabled = !locked && canClearResults,
                            onClick = {
                                showOverflowMenu = false
                                confirmClear = true
                            },
                        )
                    }
                }
            },
            colors = TopAppBarDefaults.topAppBarColors(
                containerColor = MaterialTheme.colorScheme.background,
            ),
        )
    }
    if (confirmClear) {
        AlertDialog(
            onDismissRequest = { confirmClear = false },
            title = { Text("Clear all results?") },
            text = { Text("This removes every saved seed, including hidden matches, and resets search progress. Your requirements stay.") },
            confirmButton = {
                TextButton(enabled = !locked && canClearResults, onClick = {
                    confirmClear = false
                    onClearResults()
                }) { Text("Clear all", color = MaterialTheme.colorScheme.error) }
            },
            dismissButton = { TextButton(onClick = { confirmClear = false }) { Text("Cancel") } },
        )
    }
}

/** Document and clipboard outlines in the menu's own disabled/active tint. */
@Composable
private fun DocumentGlyph(copy: Boolean = false, clipboard: Boolean = false, importing: Boolean = false) {
    val ink = LocalContentColor.current
    Canvas(Modifier.size(24.dp)) {
        val unit = size.minDimension / 24
        val stroke = 1.8f * unit
        fun line(x: Int, y: Int, endX: Int, endY: Int) =
            drawLine(ink, Offset(x * unit, y * unit), Offset(endX * unit, endY * unit), stroke, StrokeCap.Round)
        fun box(x: Int, y: Int, w: Int, h: Int) =
            drawRoundRect(ink, Offset(x * unit, y * unit), Size(w * unit, h * unit), CornerRadius(unit * 1.5f), Stroke(stroke))
        when {
            copy -> {
                box(8, 6, 12, 15)
                line(4, 17, 4, 3)
                line(4, 3, 15, 3)
            }
            clipboard -> {
                box(5, 5, 14, 16)
                box(9, 2, 6, 3)
                line(9, 11, 15, 11)
                line(9, 15, 13, 15)
            }
            else -> {
                val head = if (importing) 15 else 4
                val tail = if (importing) 10 else 9
                line(12, 4, 12, 15)
                line(7, tail, 12, head)
                line(17, tail, 12, head)
                line(4, 16, 4, 20)
                line(4, 20, 20, 20)
                line(20, 20, 20, 16)
            }
        }
    }
}
