// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.model.RingGems
import dev.seedseeker.app.model.ScoutAccessibility
import dev.seedseeker.app.model.ScoutItem
import dev.seedseeker.app.ui.theme.*

/**
 * One row of a scouted world, drawn with the gems [ringGems] says that run holds.
 * A match the engine spends as an Arcane Resin donor ([resinDonor]) is marked in
 * the resin's violet instead of green.
 */
@Composable
internal fun ScoutItemCard(
    scoutItem: ScoutItem,
    ringGems: RingGems,
    matches: Boolean,
    resinDonor: Boolean = false,
    dimmed: Boolean = false,
    modifier: Modifier = Modifier,
    shape: Shape = MaterialTheme.shapes.large,
) {
    val hasStatusBadges = scoutItem.cursed || scoutItem.secret
    val colors = MaterialTheme.colorScheme
    val choice = scoutItem.accessibility as? ScoutAccessibility.Choice
    val tint = if (resinDonor) SpdResin else SpdGreen
    val background = if (matches) {
        tint.copy(alpha = if (resinDonor) 0.17f else 0.11f).compositeOver(colors.surfaceContainer)
    } else colors.surfaceContainer
    val accessibilityLabel = when (scoutItem.accessibility) {
        ScoutAccessibility.Independent -> null
        is ScoutAccessibility.Choice -> null
        is ScoutAccessibility.Scenarios ->
            "Route group ${scoutGroupLetter(scoutItem.accessibility.group)} · access changes with room choices"
    }

    Card(
        modifier = modifier.fillMaxWidth().alpha(if (dimmed) 0.45f else 1f),
        shape = shape,
        colors = CardDefaults.cardColors(containerColor = background),
    ) {
        BoxWithConstraints(Modifier.padding(horizontal = 14.dp, vertical = 10.dp)) {
            val measurer = rememberTextMeasurer()
            val typography = MaterialTheme.typography
            val density = LocalDensity.current
            val tagStyle = itemTagStyle
            val tagPadding = itemTagPadding
            fun textWidth(text: String, style: androidx.compose.ui.text.TextStyle) =
                measurer.measure(text, style, softWrap = false).size.width
            val stackedBadges = with(density) {
                val titleWidth = textWidth(scoutItem.item.name, typography.titleMedium)
                fun tagWidth(label: String) = textWidth(label, tagStyle) + 2 * tagPadding.roundToPx() + 8.dp.roundToPx()
                val upgradeWidth = if (scoutItem.displayedUpgrade != 0) {
                    tagWidth("+${scoutItem.displayedUpgrade}")
                } else 0
                val curseWidth = if (scoutItem.cursed) tagWidth("cursed") else 0
                val secretWidth = if (scoutItem.secret) tagWidth("secret") else 0
                val mark = if (matches) {
                    tagWidth(matchLabel(resinDonor)) + MatchIconSize.roundToPx() + MatchIconGap.roundToPx()
                } else 0
                // The fork belongs with the source. Only the match pill reserves title space.
                val titleAndSprite = titleWidth + upgradeWidth + curseWidth + secretWidth + 54.dp.roundToPx()
                titleAndSprite + mark > constraints.maxWidth
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ItemSprite(
                    item = scoutItem.item,
                    spriteIndex = ringGems.spriteIndexFor(scoutItem.item),
                    glows = listOfNotNull(ItemGlows.forItem(
                        kind = scoutItem.item.kind, effect = scoutItem.effect, cursed = scoutItem.cursed,
                    )),
                    modifier = Modifier.size(40.dp),
                )
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        ScoutItemTitle(scoutItem.item.name, Modifier.weight(1f, fill = false))
                        if (scoutItem.displayedUpgrade != 0) {
                            Spacer(Modifier.width(8.dp))
                            UpgradeTag("+${scoutItem.displayedUpgrade}")
                        }
                        if (!stackedBadges && hasStatusBadges) {
                            Row(Modifier.padding(start = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                ScoutItemBadges(scoutItem)
                            }
                        }
                    }
                    if (stackedBadges) {
                        Layout(
                            modifier = Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 2.dp),
                            content = {
                                // Status badges, effect and source share one wrapped line beside the
                                // chips, so a stacked card stays two rows whenever they fit.
                                FlowRow(
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    verticalArrangement = Arrangement.spacedBy(4.dp),
                                    itemVerticalAlignment = Alignment.CenterVertically,
                                ) {
                                    if (hasStatusBadges) ScoutItemBadges(scoutItem)
                                    ScoutItemDetails(scoutItem)
                                }
                                FlowRow(
                                    modifier = Modifier.testTag("scout-item-match-choices"),
                                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                                    itemVerticalAlignment = Alignment.CenterVertically,
                                    verticalArrangement = Arrangement.spacedBy(4.dp),
                                ) {
                                    choice?.let { ChoiceGroupLabel(it) }
                                    if (matches) ScoutItemMatchChip(resinDonor)
                                }
                            },
                        ) { measurables, constraints ->
                            val loose = constraints.copy(minWidth = 0, minHeight = 0)
                            val leading = measurables[0].measure(loose)
                            val trailing = measurables[1].measure(loose)
                            val separateRows = leading.width > 0 && trailing.width > 0 &&
                                leading.width + 8.dp.roundToPx() + trailing.width > constraints.maxWidth
                            val height = if (separateRows) leading.height + 4.dp.roundToPx() + trailing.height
                                else maxOf(leading.height, trailing.height)
                            layout(constraints.maxWidth, height) {
                                leading.placeRelative(0, if (separateRows) 0 else (height - leading.height) / 2)
                                trailing.placeRelative(constraints.maxWidth - trailing.width,
                                    if (separateRows) leading.height + 4.dp.roundToPx() else (height - trailing.height) / 2)
                            }
                        }
                    } else {
                        ScoutItemDetails(scoutItem, choice)
                    }
                    accessibilityLabel?.let {
                        Spacer(Modifier.height(2.dp))
                        Text(
                            it,
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                if (matches && !stackedBadges) {
                    Spacer(Modifier.width(8.dp))
                    ScoutItemMatchChip(resinDonor)
                }
            }
        }
    }
}

@Composable
private fun ScoutItemDetails(scoutItem: ScoutItem, choice: ScoutAccessibility.Choice? = null) {
    val effectIsCurse = scoutItem.effect != null &&
        ItemCatalog.cursesFor(scoutItem.item.kind).contains(scoutItem.effect)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
        scoutItem.effect?.let { effect ->
            Text(
                effect,
                style = MaterialTheme.typography.bodySmall,
                color = if (effectIsCurse) SpdCurse else SpdTeal,
            )
        }
        Text(
            scoutItem.source.label,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        choice?.let { ChoiceGroupLabel(it) }
    }
}

/** Preserve the complete name even at narrow widths or enlarged system fonts. */
@Composable
private fun ScoutItemTitle(name: String, modifier: Modifier = Modifier) {
    val style = MaterialTheme.typography.titleMedium.copy(color = MaterialTheme.colorScheme.onSurface)
    BasicText(
        name,
        modifier = modifier,
        style = style,
        maxLines = 1,
        autoSize = TextAutoSize.StepBased(minFontSize = 1.sp, maxFontSize = style.fontSize, stepSize = 0.25.sp),
    )
}

@Composable
private fun ScoutItemBadges(scoutItem: ScoutItem) {
    if (scoutItem.cursed) ItemTag("cursed", SpdDanger.copy(alpha = 0.16f), SpdCurse)
    if (scoutItem.secret) ItemTag("secret", SpdSecret.copy(alpha = 0.16f), SpdSecret)
}

private val MatchIconSize = 14.dp
private val MatchIconGap = 2.dp

private fun matchLabel(donor: Boolean) = if (donor) "resin" else "match"

/** A donor is spent on resin, so the two roles remain distinct even without color. */
@Composable
private fun ScoutItemMatchChip(resinDonor: Boolean) {
    val ink = MaterialTheme.colorScheme.surfaceContainerLowest
    ItemTag(
        text = matchLabel(resinDonor),
        container = if (resinDonor) SpdResinPill else SpdGreen,
        content = ink,
        modifier = if (resinDonor) Modifier.semantics(mergeDescendants = true) {
            contentDescription = "Arcane Resin donor match"
        } else Modifier,
    ) {
        if (resinDonor) {
            ItemSprite(arcaneResinItem, modifier = Modifier.size(MatchIconSize).clearAndSetSemantics {})
        } else {
            Icon(Icons.Filled.Check, null, Modifier.size(MatchIconSize), tint = ink)
        }
        Spacer(Modifier.width(MatchIconGap))
    }
}
