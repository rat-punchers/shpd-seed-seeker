// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.engine.ScoutMatches
import dev.seedseeker.app.model.CatalogItem
import dev.seedseeker.app.model.ItemKind
import dev.seedseeker.app.model.ScoutAccessibility
import dev.seedseeker.app.model.ScoutItem
import dev.seedseeker.app.ui.theme.SpdGreen
import dev.seedseeker.app.ui.theme.SpdSecret

private val catalyst = CatalogItem("trinket_catalyst", "Magical catalyst", ItemKind.TRINKET, 70)

/** The placement belongs to the catalyst. Offer and transmutation order come from the deck. */
@Composable
internal fun TrinketCatalystCard(
    choices: List<IndexedValue<ScoutItem>>,
    deck: List<CatalogItem>,
    matches: ScoutMatches?,
    selectedTrinket: String?,
    enabled: Boolean,
    onSelect: (String) -> Unit,
    onOffersLayout: (Float, Float) -> Unit = { _, _ -> },
) {
    var cardCoordinates by remember { mutableStateOf<LayoutCoordinates?>(null) }
    val ordered = deck.take(4).ifEmpty { choices.map { it.value.item } }
    val colors = MaterialTheme.colorScheme
    Card(
        modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp).onGloballyPositioned { cardCoordinates = it },
        shape = MaterialTheme.shapes.large,
        colors = CardDefaults.cardColors(containerColor = colors.surfaceContainerHigh),
    ) {
        CatalystHeading(choices.first().value, applied = ordered.any { it.id == selectedTrinket })
        BoxWithConstraints(Modifier.fillMaxWidth().onGloballyPositioned { row ->
            // The pinned strip replaces just the offers as they scroll under the floor heading.
            cardCoordinates?.takeIf { it.isAttached }?.let { card ->
                onOffersLayout(row.positionInWindow().y - card.positionInWindow().y, row.size.height.toFloat())
            }
        }) {
            val cells = rememberTrinketCells(ordered, maxWidth, top = 0.dp)
            val height = cells.last().let { it.y + it.height }
            Box(Modifier.fillMaxWidth().height(height).selectableGroup()) {
                ordered.forEachIndexed { index, trinket ->
                    val applied = selectedTrinket == trinket.id
                    val matched = choices.any { it.value.item.id == trinket.id && it.index in matches?.items.orEmpty() }
                    TrinketTile(
                        trinket, index, ordered.lastIndex, applied, cells[index],
                        enabled = enabled, matched = matched,
                        onPick = { onSelect(if (applied) "none" else trinket.id) },
                    )
                }
            }
        }
        if (deck.size > 4) TransmutationOrder(deck.drop(4), matches?.transmutedTrinkets.orEmpty())
        Spacer(Modifier.height(10.dp))
    }
}

@Composable
private fun CatalystHeading(placement: ScoutItem, applied: Boolean) {
    val colors = MaterialTheme.colorScheme
    val stackStatus = LocalDensity.current.fontScale > 1.3f
    Row(
        Modifier.padding(start = 14.dp, end = 16.dp, top = 12.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        ItemSprite(catalyst, modifier = Modifier.size(36.dp).clearAndSetSemantics {})
        Column(Modifier.weight(1f)) {
            Text(catalyst.name, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                Text(placement.source.label, style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant)
                if (placement.secret) Text("Secret room", style = MaterialTheme.typography.labelSmall, color = SpdSecret)
                when (val access = placement.accessibility) {
                    ScoutAccessibility.Independent -> Unit
                    is ScoutAccessibility.Choice -> ChoiceGroupLabel(access)
                    is ScoutAccessibility.Scenarios -> Text(
                        "Route group ${scoutGroupLetter(access.group)} · access changes with room choices",
                        style = MaterialTheme.typography.labelSmall,
                    )
                }
            }
            if (stackStatus) CatalystStatus(applied)
        }
        if (!stackStatus) CatalystStatus(applied)
    }
}

@Composable
private fun CatalystStatus(applied: Boolean) {
    val colors = MaterialTheme.colorScheme
    Text(
        if (applied) "Applied +3" else "No trinket",
        style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.Bold,
        color = if (applied) colors.primary else colors.onSurfaceVariant,
    )
}

/** Number the actual sequence, keeping the same column widths if it wraps. */
@Composable
private fun TransmutationOrder(order: List<CatalogItem>, matches: Set<Int>) {
    val colors = MaterialTheme.colorScheme
    Text(
        "Transmutation order", Modifier.padding(start = 16.dp, top = 12.dp, bottom = 6.dp),
        style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant,
    )
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 10.dp)) {
        val minimum = maxOf(22.dp, 18.dp * LocalDensity.current.fontScale)
        val capacity = (maxWidth / minimum).toInt().coerceAtLeast(1)
        val rows = (order.size + capacity - 1) / capacity
        val columns = (order.size + rows - 1) / rows
        Column(
            Modifier.fillMaxWidth().background(colors.surfaceContainerLow, MaterialTheme.shapes.medium)
                .padding(vertical = 4.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            order.indices.chunked(columns).forEach { indices ->
                Row(Modifier.fillMaxWidth()) {
                    indices.forEach { index ->
                        val item = order[index]
                        val matched = index in matches
                        val fill = if (matched) Modifier.background(SpdGreen, MaterialTheme.shapes.small) else Modifier
                        Column(
                            Modifier.weight(1f).then(fill).padding(vertical = 4.dp).clearAndSetSemantics {
                                contentDescription = "Transmutation #${index + 1}: ${item.name}" +
                                    if (matched) ", matches requirement" else ""
                            },
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            ItemSprite(item, modifier = Modifier.size(22.dp))
                            Text(
                                (index + 1).toString(), style = MaterialTheme.typography.labelSmall,
                                color = if (matched) colors.surfaceContainerLowest else colors.onSurfaceVariant,
                            )
                        }
                    }
                    if (indices.size < columns) Spacer(Modifier.weight((columns - indices.size).toFloat()))
                }
            }
        }
    }
}
