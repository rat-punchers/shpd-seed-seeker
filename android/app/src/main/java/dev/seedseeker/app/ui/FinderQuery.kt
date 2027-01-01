// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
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
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.BoardEdit
import dev.seedseeker.app.model.BoardView
import dev.seedseeker.app.model.FloorRequirement
import dev.seedseeker.app.model.ItemRequirement
import dev.seedseeker.app.model.QueryPreset
import dev.seedseeker.app.model.WandmakerQuest
import kotlinx.coroutines.launch

/** The requirement board and a summary linking to the full search settings. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun QueryPage(
    requirements: List<ItemRequirement>,
    board: BoardView,
    maximumDepth: Int,
    onLimitChange: (Int) -> Unit,
    presets: List<QueryPreset>,
    onApplyPreset: (QueryPreset) -> Unit,
    onManagePresets: () -> Unit,
    autoApplyTrinket: Boolean,
    floorRequirements: List<FloorRequirement>,
    arcaneResin: Int,
    arcaneResinAuto: Boolean,
    requireBlacksmith: Boolean,
    excludeBlacksmithRewards: Boolean,
    wandmakerQuest: WandmakerQuest?,
    challenges: Int,
    isSearching: Boolean,
    validationMessage: String?,
    compactChips: Boolean,
    onEditResin: () -> Unit,
    onRemoveResin: () -> Unit,
    onAdd: (Boolean) -> Unit,
    onEdit: (Long) -> Unit,
    onBoardChange: (BoardEdit) -> Unit,
    boardFocus: Long?,
    onBoardFocused: () -> Unit,
    onSearchSettings: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val scroll = rememberScrollState()
    val scope = rememberCoroutineScope()
    Column(
        modifier = modifier
            .boardScrollHint(scroll)
            .padding(horizontal = 16.dp)
            .verticalScroll(scroll),
    ) {
        RequirementBoard(
            board = board,
            enabled = !isSearching,
            compact = compactChips,
            onChange = onBoardChange,
            onEdit = onEdit,
            onAdd = { onAdd(false) },
            focus = boardFocus,
            onFocused = onBoardFocused,
            resin = board.resin,
            onEditResin = onEditResin,
            onRemoveResin = onRemoveResin,
            modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
        )
        AnimatedVisibility(
            visible = validationMessage != null && (requirements.isNotEmpty() || floorRequirements.isNotEmpty() || (arcaneResinAuto || arcaneResin > 0)),
            enter = expandVertically(LayoutSizeSpring) + fadeIn(),
            exit = shrinkVertically(LayoutSizeSpring) + fadeOut(),
        ) {
            // Keep the last message on screen while the banner folds away.
            var shown by remember { mutableStateOf(validationMessage.orEmpty()) }
            if (validationMessage != null) shown = validationMessage
            NoticeBanner(
                text = shown,
                container = MaterialTheme.colorScheme.errorContainer,
                content = MaterialTheme.colorScheme.onErrorContainer,
                icon = true,
                modifier = Modifier.padding(top = 10.dp).shakeOnChange(shown),
            )
        }
        Spacer(Modifier.height(10.dp))
        var blanketsExpanded by remember { mutableStateOf(false) }
        var showBlanketHelp by remember { mutableStateOf(false) }
        val blanketCount = board.blanketCount
        Surface(
            shape = MaterialTheme.shapes.extraLarge,
            color = MaterialTheme.colorScheme.surfaceContainerLow,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Row(
                        Modifier
                            .weight(1f)
                            .clip(MaterialTheme.shapes.extraLarge)
                            .clickable { blanketsExpanded = !blanketsExpanded }
                            .semantics {
                                contentDescription = if (blanketsExpanded) "Collapse blankets" else "Expand blankets"
                            }
                            .padding(start = 16.dp, top = 12.dp, bottom = 12.dp, end = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        ShapeBackdrop(
                            MaterialShapes.Puffy,
                            if (blanketCount > 0) MaterialTheme.colorScheme.secondaryContainer
                            else MaterialTheme.colorScheme.surfaceContainerHighest,
                            Modifier.size(26.dp).popOnChange(blanketCount),
                        ) {
                            Text(
                                "$blanketCount",
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = FontWeight.Bold,
                                color = MaterialTheme.colorScheme.onSecondaryContainer,
                            )
                        }
                        Spacer(Modifier.width(10.dp))
                        Text(
                            "Blanket Requirements",
                            style = MaterialTheme.typography.titleSmall,
                            modifier = Modifier.weight(1f),
                        )
                        val turn by animateFloatAsState(
                            if (blanketsExpanded) 180f else 0f,
                            MaterialTheme.motionScheme.fastSpatialSpec(),
                            label = "blanket-chevron",
                        )
                        Icon(
                            Icons.Filled.KeyboardArrowDown,
                            contentDescription = null,
                            modifier = Modifier.rotate(turn),
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    IconButton(onClick = { showBlanketHelp = true }, shapes = IconButtonDefaults.shapes()) {
                        Icon(
                            Icons.Filled.Info,
                            contentDescription = "About blanket requirements",
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                AnimatedVisibility(
                    visible = blanketsExpanded,
                    enter = expandVertically(LayoutSizeSpring) + fadeIn(),
                    exit = shrinkVertically(LayoutSizeSpring) + fadeOut(),
                ) {
                    RequirementBoard(
                        board = board, blanket = true, enabled = !isSearching,
                        compact = compactChips, onChange = onBoardChange,
                        onEdit = onEdit, onAdd = { onAdd(true) },
                        focus = boardFocus, onFocused = onBoardFocused,
                        modifier = Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = 14.dp),
                    )
                }
            }
        }
        if (showBlanketHelp) {
            AlertDialog(
                onDismissRequest = { showBlanketHelp = false },
                icon = {
                    ShapeBackdrop(MaterialShapes.Puffy, MaterialTheme.colorScheme.secondaryContainer, Modifier.size(48.dp)) {
                        Icon(Icons.Filled.Info, contentDescription = null, tint = MaterialTheme.colorScheme.onSecondaryContainer)
                    }
                },
                title = { Text("Blanket Requirements") },
                text = {
                    Column(Modifier.verticalScroll(rememberScrollState())) {
                        Text("A blanket adds a rule to items already matched by your search, including wands contributing Arcane Resin.")
                        Spacer(Modifier.height(12.dp))
                        Text("Each blanket needs one item that meets all its rules. Different blankets may share a match.")
                        Spacer(Modifier.height(12.dp))
                        Text("Example", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.secondary)
                        Text("Require Lightning, Disintegration and Frost at +2 or higher. Add an Any wand blanket at exactly +3 from the Wandmaker. One of those three wands must qualify.")
                    }
                },
                dismissButton = {
                    if (!isSearching) TextButton(onClick = {
                        showBlanketHelp = false
                        blanketsExpanded = true
                        onAdd(true)
                    }) { Text("Add blanket") }
                },
                confirmButton = { TextButton(onClick = { showBlanketHelp = false }) { Text("Got it") } },
            )
        }
        Spacer(Modifier.height(8.dp))
        DungeonPicker(maximumDepth, enabled = !isSearching, onChange = onLimitChange)
        Spacer(Modifier.height(14.dp))
        SearchSettingsLink(
            summary = listOfNotNull(
                scopeSummaryText(null, requireBlacksmith, excludeBlacksmithRewards, wandmakerQuest, challenges)
                    .takeIf { it.isNotEmpty() },
                "AutoTrinket off".takeUnless { autoApplyTrinket },
                floorRequirements.takeIf { it.isNotEmpty() }?.joinToString(", ", prefix = "Required floors: ") { "${it.depth}" },
            ).joinToString(" · ").ifEmpty { "Quests, challenges, workers" },
            onClick = onSearchSettings,
        )
        if (!isSearching) {
            PresetShelf(
                presets = presets,
                onManage = onManagePresets,
                onApply = { preset ->
                    onApplyPreset(preset)
                    scope.launch { scroll.animateScrollTo(0) }
                },
            )
        }
        Spacer(Modifier.height(20.dp))
    }
}

/** Keep a visible scroll cue when short windows cut off the next control. */
@Composable
private fun Modifier.boardScrollHint(scroll: ScrollState): Modifier {
    val colors = MaterialTheme.colorScheme
    return drawWithContent {
        drawContent()
        if (scroll.maxValue <= 0 || scroll.maxValue == Int.MAX_VALUE || size.height <= 0f) return@drawWithContent
        if (scroll.canScrollForward) {
            val top = (size.height - 22.dp.toPx()).coerceAtLeast(0f)
            drawRect(
                brush = Brush.verticalGradient(
                    listOf(colors.background.copy(alpha = 0f), colors.background), startY = top, endY = size.height,
                ),
                topLeft = Offset(0f, top), size = Size(size.width, size.height - top),
            )
        }
        val inset = 6.dp.toPx()
        val track = (size.height - 2 * inset).coerceAtLeast(0f)
        val thumb = (track * size.height / (size.height + scroll.maxValue)).coerceAtLeast(24.dp.toPx()).coerceAtMost(track)
        val top = inset + (track - thumb) * scroll.value / scroll.maxValue
        val x = if (layoutDirection == LayoutDirection.Ltr) size.width - inset else inset
        drawLine(
            colors.onSurfaceVariant.copy(alpha = 0.65f), start = Offset(x, top), end = Offset(x, top + thumb),
            strokeWidth = 3.dp.toPx(), cap = StrokeCap.Round,
        )
    }
}
