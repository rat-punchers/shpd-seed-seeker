// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.BoardView
import dev.seedseeker.app.model.SearchStatus
import kotlin.math.roundToInt

/** Keep the board and live results visible together when each can have a phone's width. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun FinderPanes(
    board: BoardView,
    foundCount: Int,
    status: SearchStatus?,
    isSearching: Boolean,
    refinePhase: RefinePhase?,
    error: String?,
    showResults: Boolean,
    onPage: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    query: @Composable (Modifier, Boolean) -> Unit,
    results: @Composable (Modifier) -> Unit,
) {
    BoxWithConstraints(modifier, contentAlignment = Alignment.TopCenter) {
        val wide = maxWidth >= 700.dp
        // The board and its two headers share this space with the preset shelf.
        val shortBoard = maxHeight < 460.dp
        val queryHeader: @Composable (() -> Float) -> Unit = { fraction ->
            PageHeader(
                title = "Requirements",
                count = board.ordinaryCount + if (board.resin != null) 1 else 0,
                polygon = MaterialShapes.Clover4Leaf,
                accent = MaterialTheme.colorScheme.primaryContainer,
                onAccent = MaterialTheme.colorScheme.onPrimaryContainer,
                summary = requirementsSummaryText(board),
                open = wide || !showResults,
                openFraction = fraction,
                openDescription = "Show requirements",
                onOpen = { onPage(false) },
            )
        }
        val resultsHeader: @Composable (() -> Float) -> Unit = { fraction ->
            ResultsHeader(
                resultCount = foundCount,
                status = status,
                isSearching = isSearching,
                refinePhase = refinePhase,
                open = wide || showResults,
                openFraction = fraction,
                onOpen = { onPage(true) },
            )
            AnimatedVisibility(
                visible = error != null,
                enter = expandVertically() + fadeIn(),
                exit = shrinkVertically() + fadeOut(),
            ) {
                NoticeBanner(
                    text = error.orEmpty(),
                    container = MaterialTheme.colorScheme.errorContainer,
                    content = MaterialTheme.colorScheme.onErrorContainer,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                )
            }
        }
        if (wide) {
            Row(Modifier.widthIn(max = 1360.dp).fillMaxSize()) {
                Column(Modifier.weight(1f)) {
                    queryHeader { 1f }
                    query(Modifier.fillMaxWidth().weight(1f), shortBoard)
                }
                VerticalDivider(Modifier.padding(vertical = 12.dp))
                Column(Modifier.weight(1f)) {
                    resultsHeader { 1f }
                    results(Modifier.weight(1f))
                }
            }
        } else {
            CompactFinder(showResults, queryHeader, resultsHeader, { query(it, shortBoard) }, results)
        }
    }
}

@Composable
private fun CompactFinder(
    showResults: Boolean,
    queryHeader: @Composable (() -> Float) -> Unit,
    resultsHeader: @Composable (() -> Float) -> Unit,
    query: @Composable (Modifier) -> Unit,
    results: @Composable (Modifier) -> Unit,
) {
    // The two pages are one accordion: turning the page morphs the space from
    // one to the other on a spring rather than swapping them outright.
    // The fraction is read only while measuring and drawing, so a page turn
    // re-lays out the screen each frame without recomposing the board.
    val pageAnimation = remember { Animatable(if (showResults) 1f else 0f) }
    LaunchedEffect(showResults) { pageAnimation.animateTo(if (showResults) 1f else 0f, LayoutFractionSpring) }
    val resultsFraction = { pageAnimation.value.coerceIn(0f, 1f) }
    // Whether each page is on screen at all; these flip only at the ends of a turn.
    val queryShown by remember { derivedStateOf { pageAnimation.value < 1f } }
    val resultsShown by remember { derivedStateOf { pageAnimation.value > 0f } }
    PageAccordion(resultsFraction, Modifier.widthIn(max = 680.dp).fillMaxSize()) {
        queryHeader { 1f - resultsFraction() }
        if (queryShown) {
            query(Modifier.layoutId(QueryPageId).clipToBounds().graphicsLayer { alpha = 1f - resultsFraction() })
        }
        HorizontalDivider(Modifier.padding(horizontal = 16.dp))
        resultsHeader(resultsFraction)
        if (resultsShown) {
            results(Modifier.layoutId(ResultsPageId).clipToBounds().graphicsLayer { alpha = resultsFraction() })
        }
    }
}

private const val QueryPageId = "query-page"
private const val ResultsPageId = "results-page"

/**
 * A column whose two pages share the height left over by everything else:
 * the requirements page gets `1 - fraction` of it and the results page
 * `fraction`, so a page turn morphs one into the other. A page on its own
 * takes its share of the whole space; the rest of the children stack at
 * their natural heights, in order.
 */
@Composable
private fun PageAccordion(fraction: () -> Float, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Layout(content, modifier) { measurables, constraints ->
        val loose = constraints.copy(minHeight = 0)
        val isPage = { m: Measurable -> m.layoutId == QueryPageId || m.layoutId == ResultsPageId }
        val fixed = measurables.filterNot(isPage).associateWith { it.measure(loose) }
        val remaining = (constraints.maxHeight - fixed.values.sumOf { it.height }).coerceAtLeast(0)
        val f = fraction()
        val hasQuery = measurables.any { it.layoutId == QueryPageId }
        val queryHeight = if (hasQuery) (remaining * (1f - f)).roundToInt().coerceIn(0, remaining) else 0
        val resultsHeight = if (hasQuery) remaining - queryHeight else (remaining * f).roundToInt().coerceIn(0, remaining)
        val placeables = measurables.map { m ->
            val height = if (m.layoutId == QueryPageId) queryHeight else resultsHeight
            fixed[m] ?: m.measure(loose.copy(minHeight = height, maxHeight = height))
        }
        layout(constraints.maxWidth, constraints.maxHeight) {
            var y = 0
            placeables.forEach {
                it.placeRelative(0, y)
                y += it.height
            }
        }
    }
}
