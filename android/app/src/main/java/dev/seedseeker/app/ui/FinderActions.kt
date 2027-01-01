// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ContainedLoadingIndicator
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.SearchStatus

/**
 * The finder's hero control. At rest it is a big, bouncy Search button; the
 * moment a search starts it morphs into a live panel — a shape-shifting
 * loading seal, a wavy progress line and the numbers that matter, with the
 * match count shouting and throwing sparkles as seeds turn up.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun SearchActionBar(
    canSearch: Boolean,
    status: SearchStatus?,
    seedsPerSecond: Double,
    gpuScreening: String?,
    elapsedSeconds: Long,
    refineProgress: RefineProgress?,
    isSearching: Boolean,
    isPreparing: Boolean = false,
    foundCount: Int,
    onSearch: () -> Unit,
    onCancel: () -> Unit,
) {
    Surface(
        color = MaterialTheme.colorScheme.surfaceContainer,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
    ) {
        AnimatedContent(
            targetState = isSearching,
            transitionSpec = {
                (fadeIn(tween(220, delayMillis = 60)) + scaleIn(spring(0.7f, 380f), initialScale = 0.85f))
                    .togetherWith(fadeOut(tween(100)) + scaleOut(targetScale = 0.9f))
                    .using(SizeTransform(clip = false) { _, _ -> LayoutSizeSpring })
            },
            contentAlignment = Alignment.Center,
            label = "search-bar",
        ) { searching ->
            if (searching) {
                SearchingPanel(
                    status = status,
                    seedsPerSecond = seedsPerSecond,
                    gpuScreening = gpuScreening,
                    elapsedSeconds = elapsedSeconds,
                    refineProgress = refineProgress,
                    isPreparing = isPreparing,
                    foundCount = foundCount,
                    onCancel = onCancel,
                )
            } else {
                val interaction = remember { MutableInteractionSource() }
                Box(
                    Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Button(
                        onClick = onSearch,
                        enabled = canSearch,
                        colors = ButtonDefaults.buttonColors(
                            disabledContainerColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                            disabledContentColor = MaterialTheme.colorScheme.onSurfaceVariant,
                        ),
                        modifier = Modifier
                            .widthIn(max = 560.dp)
                            .fillMaxWidth()
                            .height(60.dp)
                            .pressScale(interaction, pressed = 0.95f)
                            // The query just became runnable: the button says so.
                            .popOnChange(canSearch, peak = 1.05f),
                        shapes = ButtonDefaults.shapes(),
                        interactionSource = interaction,
                    ) {
                        ShapeBackdrop(
                            SeekerShapes.Seed,
                            if (canSearch) MaterialTheme.colorScheme.onPrimary.copy(alpha = 0.16f) else Color.Transparent,
                            Modifier.size(34.dp),
                        ) {
                            Icon(Icons.Filled.Search, contentDescription = null, modifier = Modifier.size(20.dp))
                        }
                        Spacer(Modifier.width(10.dp))
                        Text("Search", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun SearchingPanel(
    status: SearchStatus?,
    seedsPerSecond: Double,
    gpuScreening: String?,
    elapsedSeconds: Long,
    refineProgress: RefineProgress?,
    isPreparing: Boolean,
    foundCount: Int,
    onCancel: () -> Unit,
) {
    val haptics = LocalHapticFeedback.current
    // The first match of a run is worth a tap on the wrist — but only when it
    // lands while watching, not when coming back to a run that already has some.
    var awaitingFirst by remember { mutableStateOf(foundCount == 0) }
    LaunchedEffect(foundCount > 0) {
        if (foundCount > 0 && awaitingFirst) {
            awaitingFirst = false
            haptics.performHapticFeedback(HapticFeedbackType.Confirm)
        }
    }
    Column(Modifier.fillMaxWidth().padding(bottom = 12.dp)) {
        if (refineProgress != null && refineProgress.total > 0) {
            LinearWavyProgressIndicator(
                progress = { refineProgress.checked.toFloat() / refineProgress.total },
                modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 10.dp),
            )
        } else {
            LinearWavyProgressIndicator(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 10.dp),
            )
        }
        Row(
            Modifier.padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ContainedLoadingIndicator(
                modifier = Modifier.size(48.dp),
                containerColor = MaterialTheme.colorScheme.primaryContainer,
                indicatorColor = MaterialTheme.colorScheme.primary,
            )
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    when {
                        isPreparing -> "Preparing search…"
                        refineProgress != null -> "Checking saved seeds"
                        else -> "Searching the dungeon"
                    },
                    style = MaterialTheme.typography.titleSmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    if (refineProgress != null) "${refineProgress.checked} of ${refineProgress.total} checked"
                    else searchEstimateText(status, seedsPerSecond),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Spacer(Modifier.width(8.dp))
            val stopInteraction = remember { MutableInteractionSource() }
            FilledTonalButton(
                onClick = onCancel,
                shapes = ButtonDefaults.shapes(),
                interactionSource = stopInteraction,
                modifier = Modifier.pressScale(stopInteraction),
                contentPadding = PaddingValues(start = 12.dp, end = 16.dp),
            ) {
                // A drawn stop square: the one glyph the core icon set lacks.
                Box(
                    Modifier
                        .size(12.dp)
                        .clip(RoundedCornerShape(3.dp))
                        .background(MaterialTheme.colorScheme.onSecondaryContainer),
                )
                Spacer(Modifier.width(8.dp))
                Text("Cancel")
            }
        }
        Spacer(Modifier.height(10.dp))
        Row(
            // As tall as the tallest tile: the GPU label may need a second line.
            Modifier.fillMaxWidth().height(IntrinsicSize.Min).padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            // Preparing and checking saved seeds are work for the CPU alone.
            val scanning = !isPreparing && refineProgress == null
            val rate = if (scanning) formatSeedRate(seedsPerSecond) else "—"
            if (scanning && gpuScreening != null) {
                StatTile(
                    value = rate,
                    label = GPU_RATE_LABEL,
                    highlight = StatHighlight.GPU,
                    // A description replaces the texts for screen readers, so it repeats the rate.
                    modifier = Modifier.semantics(mergeDescendants = true) {
                        contentDescription = "$rate $GPU_RATE_LABEL. $gpuScreening"
                    },
                )
            } else {
                StatTile(value = rate, label = "seeds/s")
            }
            StatTile(value = formatElapsedTime(elapsedSeconds), label = "elapsed")
            StatTile(
                value = if (refineProgress != null) "${refineProgress.checked}" else compactCount(status?.scannedSeeds ?: 0L),
                label = if (refineProgress != null) "checked" else "scanned",
            )
            StatTile(
                value = compactCount(foundCount.toLong()),
                label = "found",
                highlight = if (foundCount > 0) StatHighlight.FOUND else StatHighlight.NONE,
                modifier = Modifier.popOnChange(foundCount, peak = 1.15f),
            )
        }
    }
}
