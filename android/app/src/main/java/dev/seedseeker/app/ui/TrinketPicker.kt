// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import dev.seedseeker.app.model.CatalogItem
import kotlinx.coroutines.flow.first

/** Keep the tray's raised end over the four sprites, without moving the map or floor list. */
private object TrinketPosition : PopupPositionProvider {
    override fun calculatePosition(
        anchorBounds: IntRect,
        windowSize: IntSize,
        layoutDirection: LayoutDirection,
        popupContentSize: IntSize,
    ): IntOffset {
        val start = if (layoutDirection == LayoutDirection.Ltr) anchorBounds.right - popupContentSize.width else anchorBounds.left
        return IntOffset(
            start.coerceIn(0, (windowSize.width - popupContentSize.width).coerceAtLeast(0)),
            anchorBounds.top.coerceIn(0, (windowSize.height - popupContentSize.height).coerceAtLeast(0)),
        )
    }
}

@Composable
internal fun TrinketPicker(
    offers: List<CatalogItem>,
    selectedTrinket: String?,
    enabled: Boolean,
    onSelect: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    if (offers.isEmpty()) return
    val choices = remember(offers) { offers.take(4) }
    val motion = LocalMotionEnabled.current
    // A same-seed rescout temporarily disables input. It must not recreate the
    // tray or undo the selection while the four tiles are returning home.
    var expanded by remember(choices) { mutableStateOf(false) }
    var picking by remember(choices) { mutableStateOf<String?>(null) }
    val progress = remember(choices) { Animatable(0f) }
    val moving by remember(progress) { derivedStateOf { progress.value > 0f } }
    val applySelection by rememberUpdatedState(onSelect)
    LaunchedEffect(picking) {
        val id = picking ?: return@LaunchedEffect
        // Show the selection immediately, but let the tiles land before Scout
        // replaces the floor list or redraws the map underneath them.
        if (motion) snapshotFlow { progress.value }.first { it <= StripHandoff }
        applySelection(id)
    }
    LaunchedEffect(moving, enabled) {
        if (!moving && enabled) picking = null
    }
    val current = choices.find { it.id == (picking ?: selectedTrinket) }
    Box(modifier, contentAlignment = Alignment.CenterEnd) {
        var top by remember { mutableIntStateOf(0) }
        BoxWithConstraints(Modifier.width(184.dp).height(48.dp).onGloballyPositioned {
            top = it.positionInWindow().y.toInt()
        }) {
            val anchorWidth = maxWidth
            val press = remember { MutableInteractionSource() }
            Box(
                // The popup and activity post frames independently. Restore the
                // strip under the parked tiles before the popup window goes away.
                Modifier.fillMaxSize().graphicsLayer { alpha = if (progress.value <= StripHandoff) 1f else 0f }
                    .clickable(press, indication = null, enabled = enabled, role = Role.Button) { expanded = true }
                    .semantics {
                        contentDescription = "Choose trinket"
                        stateDescription = current?.let { "${it.name}, applied +3" } ?: "No trinket"
                    },
            ) {
                choices.forEachIndexed { i, item ->
                    TrinketTile(item, i, choices.lastIndex, item == current, stripCell(i, choices.size, anchorWidth))
                }
            }
            if (expanded || moving) {
                val window = LocalWindowInfo.current.containerSize
                val width = with(LocalDensity.current) { (window.width.toDp() - 32.dp).coerceIn(anchorWidth, 420.dp) }
                val available = with(LocalDensity.current) { (window.height - top).toDp().coerceAtLeast(48.dp) }
                Popup(
                    popupPositionProvider = TrinketPosition,
                    onDismissRequest = { expanded = false },
                    properties = PopupProperties(focusable = true),
                ) {
                    LaunchedEffect(expanded, motion) {
                        val target = if (expanded) 1f else 0f
                        if (motion) {
                            if (expanded) withFrameNanos {}
                            progress.animateTo(target, tween(
                                durationMillis = if (expanded) 430 else 380,
                                easing = CubicBezierEasing(0.33f, 0f, 0.30f, 1f),
                            ))
                        } else progress.snapTo(target)
                    }
                    TrinketTray(
                        choices, current, anchorWidth, { progress.value },
                        modifier = Modifier.width(width).heightIn(max = available),
                        onClose = { expanded = false },
                        onPick = { item ->
                            if (expanded && enabled) {
                                expanded = false
                                if (item != current) picking = item?.id ?: "none"
                            }
                        },
                    )
                }
            }
        }
    }
}
