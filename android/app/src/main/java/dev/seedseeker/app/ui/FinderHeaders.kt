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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import androidx.graphics.shapes.RoundedPolygon
import dev.seedseeker.app.model.BoardView
import dev.seedseeker.app.model.SearchState
import dev.seedseeker.app.model.SearchStatus

/**
 * The title line of the requirements page. Its count sits in a little
 * clover that shouts when the count changes. Only the closed page's header
 * is a control — it opens that page, in place of the other — and only it
 * carries a chevron and a one-line summary of what it hides.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PageHeader(
    title: String,
    count: Int,
    polygon: RoundedPolygon,
    accent: Color,
    onAccent: Color,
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
        ShapeBackdrop(polygon, accent, Modifier.size(30.dp).popOnChange(count)) {
            Text(
                "$count",
                style = MaterialTheme.typography.labelLarge,
                fontWeight = FontWeight.Bold,
                color = onAccent,
            )
        }
        Spacer(Modifier.width(10.dp))
        Text(
            title, style = MaterialTheme.typography.titleMedium,
            fontSize = if (open) 20.sp else 16.sp, fontWeight = FontWeight.Bold,
        )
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

/**
 * The chevron on a page header: it turns as the page opens and fades away
 * once the page is the one on show, since an open page has nothing to open.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun HeaderChevron(open: Boolean, openFraction: () -> Float, pointsDown: Boolean, description: String) {
    if (open) return
    Surface(
        shape = CircleShape,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier = Modifier.size(28.dp).graphicsLayer { alpha = 1f - openFraction() },
    ) {
        Icon(
            Icons.Filled.KeyboardArrowDown,
            contentDescription = if (open) null else description,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier
                .padding(4.dp)
                .graphicsLayer { rotationZ = (if (pointsDown) 0f else 180f) + 180f * openFraction() },
        )
    }
}

/**
 * The results page's title: a live light and status while a search runs,
 * and a count in a seal that shouts every time the engine lands a match.
 */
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
            // Above the list below, so its match bursts are never hidden under rows.
            .zIndex(1f)
            .heightIn(min = 48.dp)
            .then(if (open) Modifier.semantics { heading() } else Modifier.clickable(onClick = onOpen))
            .semantics { contentDescription = description }
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val colors = MaterialTheme.colorScheme
        val badge = Modifier.popOnChange(resultCount, peak = 1.35f)
            .celebrate(
                milestoneOf(resultCount) * 2 + if (status?.state == SearchState.COMPLETED && resultCount > 0) 1 else 0,
                CelebrationColors, count = 12, reach = 38f,
            )
        // Let larger totals take their natural width. Rounding to 1.0K hides late matches.
        if (resultCount >= 100) {
            Surface(shape = CircleShape, color = colors.tertiary, modifier = badge) {
                Text(
                    resultCount.toString(), modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp),
                    style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.Bold,
                    color = colors.onTertiary, maxLines = 1,
                )
            }
        } else {
            ShapeBackdrop(
                polygon = SeekerShapes.Seed,
                color = if (resultCount > 0) colors.tertiary else colors.surfaceContainerHighest,
                modifier = badge.size(30.dp),
            ) {
                Text(
                    resultCount.toString(), style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.Bold,
                    color = if (resultCount > 0) colors.onTertiary else colors.onSurfaceVariant, maxLines = 1,
                )
            }
        }
        Spacer(Modifier.width(10.dp))
        Text("Results", style = MaterialTheme.typography.titleMedium,
            fontSize = if (open) 20.sp else 16.sp, fontWeight = FontWeight.Bold)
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

/** The celebration milestones a result count crosses: the first find, then ever rarer round numbers. */
internal fun milestoneOf(count: Int): Int =
    listOf(1, 5, 10, 25, 50, 100, 250, 500, 1_000).count { count >= it }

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
