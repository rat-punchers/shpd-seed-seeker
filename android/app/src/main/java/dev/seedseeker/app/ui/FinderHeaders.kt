// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.BoardView
import dev.seedseeker.app.model.SearchState
import dev.seedseeker.app.model.SearchStatus

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PageHeader(
    title: String,
    count: Int,
    summary: String?,
    open: Boolean,
    openFraction: () -> Float,
    openDescription: String,
    onOpen: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .then(if (open) Modifier.semantics { heading() } else Modifier.clickable(onClick = onOpen))
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(title, style = MaterialTheme.typography.titleMedium)
        if (count > 0) {
            Spacer(Modifier.width(8.dp))
            Text("$count", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
        }
        Spacer(Modifier.width(8.dp))
        if (!summary.isNullOrEmpty() && !open) {
            Text(
                summary,
                modifier = Modifier.weight(1f).graphicsLayer { alpha = 1f - openFraction() },
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        } else {
            Spacer(Modifier.weight(1f))
        }
        HeaderChevron(open = open, openFraction = openFraction, pointsDown = true, description = openDescription)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun HeaderChevron(open: Boolean, openFraction: () -> Float, pointsDown: Boolean, description: String) {
    if (open) return
    Icon(
        Icons.Filled.KeyboardArrowDown,
        contentDescription = description,
        tint = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.graphicsLayer {
            alpha = 1f - openFraction()
            rotationZ = (if (pointsDown) 0f else 180f) + 180f * openFraction()
        },
    )
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ResultsHeader(
    resultCount: Int,
    status: SearchStatus?,
    isSearching: Boolean,
    refinePhase: RefinePhase?,
    open: Boolean,
    openFraction: () -> Float,
    onOpen: () -> Unit,
) {
    val description = resultsHeaderText(resultCount, status?.state, isSearching, refinePhase)
    val stateLabel = when {
        isSearching && refinePhase == RefinePhase.FILTERING -> "refining"
        isSearching && refinePhase == RefinePhase.SCANNING -> "searching"
        isSearching -> "live"
        status?.state == SearchState.COMPLETED -> "complete"
        status?.state == SearchState.CANCELLED -> "stopped"
        else -> null
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .then(if (open) Modifier.semantics { heading() } else Modifier.clickable(onClick = onOpen))
            .semantics { contentDescription = description }
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val colors = MaterialTheme.colorScheme
        Text("Results", style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.width(8.dp))
        Text(
            resultCount.toString(), style = MaterialTheme.typography.labelLarge,
            color = if (resultCount > 0) colors.primary else colors.onSurfaceVariant, maxLines = 1,
        )
        Spacer(Modifier.width(10.dp))
        AnimatedContent(
            targetState = stateLabel,
            transitionSpec = {
                (slideInVertically { it } + fadeIn()).togetherWith(slideOutVertically { -it } + fadeOut())
            },
            label = "results-state",
        ) { label ->
            if (label != null) {
                Surface(
                    shape = CircleShape,
                    color = if (isSearching) MaterialTheme.colorScheme.primaryContainer
                    else MaterialTheme.colorScheme.surfaceContainerHigh,
                ) {
                    Row(
                        Modifier.padding(start = 8.dp, end = 10.dp, top = 3.dp, bottom = 3.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (isSearching) {
                            PulsingDot(MaterialTheme.colorScheme.primary, Modifier.size(10.dp))
                            Spacer(Modifier.width(6.dp))
                        }
                        Text(
                            label,
                            style = MaterialTheme.typography.labelMedium,
                            color = if (isSearching) MaterialTheme.colorScheme.onPrimaryContainer
                            else MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
        Spacer(Modifier.weight(1f))
        HeaderChevron(open = open, openFraction = openFraction, pointsDown = false, description = "Show results")
    }
}

/**
 * What the board asks for, in a line: each slot by its chips' names and
 * `×N` badges, a cluster's alternatives joined by "or" (`Wand of Frost ×2 or
 * Wand of Disintegration`), then the Arcane Resin chip by its amount tag
 * (`Auto`, `≥6`, always its first) and name — all in the requirement
 * editor's words.
 */
internal fun requirementsSummaryText(board: BoardView): String =
    (
        board.items.map { item ->
            buildString {
                if (item.blanket) append("Blanket: ")
                append(
                    item.chips.joinToString(" or ") { chip ->
                        listOfNotNull(chip.name, chip.countBadge?.text).joinToString(" ")
                    },
                )
            }
        } + listOfNotNull(board.resin?.let { resin -> listOfNotNull(resin.tags.firstOrNull()?.text, resin.name).joinToString(" ") })
    ).joinToString(" · ")
