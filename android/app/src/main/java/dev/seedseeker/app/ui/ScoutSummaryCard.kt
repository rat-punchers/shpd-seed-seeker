// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipData
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Info
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.toClipEntry
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.util.lerp
import dev.seedseeker.app.engine.ScoutMatches
import dev.seedseeker.app.model.ScoutItem
import dev.seedseeker.app.model.ScoutWorld
import kotlinx.coroutines.launch
import kotlin.math.ceil
import kotlin.math.roundToInt

@Composable
internal fun ScoutSummaryCard(
    world: ScoutWorld,
    matches: ScoutMatches?,
    collapseProgress: () -> Float,
    onCollapseDistanceChanged: (Float) -> Unit,
    modifier: Modifier = Modifier,
) {
    // Keep scroll-driven recomposition inside the summary, away from the floor list.
    val progress = collapseProgress()
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    val floors = remember(world.items) { world.items.map(ScoutItem::depth).distinct().size }
    val itemsLabel = if (world.items.size == 1) "1 item" else "${world.items.size} items"
    val floorsLabel = if (floors == 1) "1 floor" else "$floors floors"
    val matchText = matches?.let { scoutMatchText(it.matchedSlots, it.totalSlots) }
    val labelStyle = MaterialTheme.typography.labelMedium
    val matchTextSize = rememberTextMeasurer().measure(matchText.orEmpty(), labelStyle, maxLines = 1).size
    val seedScale = lerp(1f, 20f / 24f, progress)
    val seedOrigin = if (LocalLayoutDirection.current == LayoutDirection.Ltr) 0f else 1f
    var showInfo by remember(world.seed) { mutableStateOf(false) }
    if (showInfo && world.itemMappings != null) {
        SeedInfoDialog(world.seed, world.itemMappings, onDismiss = { showInfo = false })
    }
    Card(
        modifier = modifier.fillMaxWidth().testTag("scout-summary").semantics {
            if (progress == 1f) contentDescription = "$itemsLabel, $floorsLabel"
        },
        shape = MaterialTheme.shapes.large,
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
    ) {
        Layout(
            content = {
                Text(
                    world.seed,
                    modifier = Modifier.testTag("scout-seed"),
                    style = MaterialTheme.typography.headlineSmall.copy(
                        fontSize = 24.sp,
                        lineHeight = 32.sp,
                        fontFamily = FontFamily.Monospace,
                    ),
                    color = MaterialTheme.colorScheme.tertiary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (world.itemMappings != null) {
                        IconButton(onClick = { showInfo = true }) {
                            Icon(Icons.Filled.Info, contentDescription = "Seed information")
                        }
                    }
                    TextButton(onClick = {
                        scope.launch {
                            clipboard.setClipEntry(ClipData.newPlainText("Seed", world.seed).toClipEntry())
                        }
                    }) { Text("Copy") }
                }
                Text(
                    "$itemsLabel · $floorsLabel",
                    style = labelStyle,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.testTag("scout-counts").graphicsLayer {
                        alpha = (1f - progress * 1.6f).coerceIn(0f, 1f)
                    }.then(if (progress >= 0.625f) Modifier.clearAndSetSemantics {} else Modifier),
                )
                if (matches != null) {
                    RequirementBadge(matches, progress)
                }
            },
        ) { measurables, constraints ->
            val padding = 14.dp.roundToPx()
            val gap = 8.dp.roundToPx()
            val width = constraints.maxWidth
            val innerWidth = (width - 2 * padding).coerceAtLeast(0)
            val loose = Constraints(maxWidth = innerWidth)
            val copy = measurables[1].measure(loose)
            val badgeHeight = maxOf(32.dp.roundToPx(), matchTextSize.height + 12.dp.roundToPx())
            val expandedBadgeWidth = if (matches == null) 0 else {
                (matchTextSize.width + 24.dp.roundToPx()).coerceAtMost(innerWidth)
            }
            val badgeWidth = lerp(expandedBadgeWidth, badgeHeight, progress)
            val badge = if (matches == null) null else measurables[3].measure(Constraints.fixed(badgeWidth, badgeHeight))
            val seedWidth = (innerWidth - copy.width - if (badge != null) {
                ((badgeHeight + 2 * gap) * progress).roundToInt()
            } else 0).coerceAtLeast(0)
            // Keep each seed intact, even beside the copy, info and match controls on narrow phones.
            val seed = measurables[0].measure(Constraints())
            val scale = minOf(seedScale, seedWidth.toFloat() / seed.width.coerceAtLeast(1))
            val counts = measurables[2].measure(loose)
            val stacked = badge != null && counts.width + gap + expandedBadgeWidth > innerWidth
            val rowHeight = maxOf(copy.height, ceil(seed.height * scale).toInt(), badge?.height ?: 0)
            val secondHeight = if (stacked) counts.height + gap + badgeHeight else maxOf(counts.height, badge?.height ?: 0)
            val top = 4.dp.roundToPx()
            val secondTop = top + rowHeight + 2.dp.roundToPx()
            val expandedHeight = secondTop + secondHeight + 8.dp.roundToPx()
            val compactHeight = rowHeight + 2 * top
            onCollapseDistanceChanged((expandedHeight - compactHeight).toFloat())
            layout(width, lerp(expandedHeight, compactHeight, progress)) {
                seed.placeRelativeWithLayer(padding, top + (rowHeight - seed.height) / 2) {
                    scaleX = scale
                    scaleY = scale
                    transformOrigin = TransformOrigin(seedOrigin, 0.5f)
                }
                copy.placeRelative(width - padding - copy.width, top + (rowHeight - copy.height) / 2)
                val countsY = if (stacked) secondTop else secondTop + (secondHeight - counts.height) / 2
                counts.placeRelative(padding, lerp(countsY, top + (rowHeight - counts.height) / 2, progress))
                badge?.placeRelative(
                    lerp(if (stacked) padding else width - padding - expandedBadgeWidth,
                        width - padding - copy.width - gap - badgeHeight, progress),
                    lerp(secondTop + secondHeight - badgeHeight, top + (rowHeight - badgeHeight) / 2, progress),
                )
            }
        }
    }
}

@Composable
private fun RequirementBadge(matches: ScoutMatches, progress: Float) {
    val hasMatches = matches.matchedSlots > 0
    val complete = hasMatches && matches.matchedSlots == matches.totalSlots
    val text = scoutMatchText(matches.matchedSlots, matches.totalSlots)
    val container = when {
        complete -> MaterialTheme.colorScheme.primary
        hasMatches -> MaterialTheme.colorScheme.primaryContainer
        else -> MaterialTheme.colorScheme.surfaceContainerHighest
    }
    val content = when {
        complete -> MaterialTheme.colorScheme.onPrimary
        hasMatches -> MaterialTheme.colorScheme.onPrimaryContainer
        else -> MaterialTheme.colorScheme.onSurfaceVariant
    }
    Layout(
        modifier = Modifier.testTag("scout-requirements")
            .celebrate(if (complete) 1 else 0, CelebrationColors, count = 14, reach = 44f)
            .clip(CircleShape).background(container)
            .clearAndSetSemantics { contentDescription = text },
        content = {
            Text(
                text,
                modifier = Modifier.graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                    .drawWithContent {
                        drawContent()
                        if (progress > 0f) {
                            // Wipe from the right of the full label, independent of the shrinking capsule.
                            val edge = size.width * (1f - progress)
                            drawRect(
                                brush = Brush.horizontalGradient(
                                    colors = listOf(Color.Black, Color.Transparent),
                                    startX = (edge - 24.dp.toPx()).coerceAtLeast(0f),
                                    endX = edge.coerceAtLeast(0.01f),
                                ),
                                blendMode = BlendMode.DstIn,
                            )
                        }
                    },
                style = MaterialTheme.typography.labelMedium,
                color = content,
                maxLines = 1,
            )
            Box(Modifier.defaultMinSize(20.dp, 20.dp).graphicsLayer {
                alpha = ((progress - 0.45f) / 0.55f).coerceIn(0f, 1f)
            }, contentAlignment = Alignment.Center) {
                // Collapsed, the badge keeps its count rather than a second info glyph
                // beside the seed-information button.
                if (complete) {
                    Icon(Icons.Filled.Check, contentDescription = null, tint = content)
                } else {
                    Text("${matches.matchedSlots}/${matches.totalSlots}", style = MaterialTheme.typography.labelSmall,
                        color = content, maxLines = 1, softWrap = false)
                }
            }
        },
    ) { measurables, constraints ->
        val label = measurables[0].measure(Constraints())
        val icon = measurables[1].measure(Constraints())
        layout(constraints.maxWidth, constraints.maxHeight) {
            label.placeRelative(12.dp.roundToPx(), (constraints.maxHeight - label.height) / 2)
            icon.placeRelative((constraints.maxWidth - icon.width) / 2, (constraints.maxHeight - icon.height) / 2)
        }
    }
}
