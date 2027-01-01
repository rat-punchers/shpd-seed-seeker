// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import dev.seedseeker.app.model.CatalogItem

/** Keep the tray's raised end over the four sprites, without moving the map or floor list. */
private object TrinketPosition : PopupPositionProvider {
    override fun calculatePosition(
        anchorBounds: IntRect,
        windowSize: IntSize,
        layoutDirection: LayoutDirection,
        popupContentSize: IntSize,
    ) = IntOffset(
        (anchorBounds.right - popupContentSize.width).coerceIn(0, (windowSize.width - popupContentSize.width).coerceAtLeast(0)),
        anchorBounds.top.coerceIn(0, (windowSize.height - popupContentSize.height).coerceAtLeast(0)),
    )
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
    val current = choices.find { it.id == selectedTrinket }
    var expanded by remember(choices, selectedTrinket, enabled) { mutableStateOf(false) }
    val progress = remember(choices) { Animatable(0f) }
    val motion = LocalMotionEnabled.current
    Box(modifier, contentAlignment = Alignment.CenterEnd) {
        BoxWithConstraints(Modifier.width(184.dp).height(48.dp)) {
            val anchorWidth = maxWidth
            val moving = progress.value > 0f
            Row(
                modifier = Modifier.fillMaxSize().clip(RoundedCornerShape(22.dp))
                    .clickable(enabled = enabled, role = Role.Button) { expanded = true }
                    .semantics {
                        contentDescription = "Choose trinket"
                        stateDescription = current?.let { "${it.name}, applied +3" } ?: "No trinket"
                    }
                    .padding(vertical = 4.dp).alpha(if (moving) 0f else if (enabled) 1f else 0.6f),
                horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                choices.forEachIndexed { i, item ->
                    val active = item == current
                    val colors = MaterialTheme.colorScheme
                    val shape = RoundedCornerShape(
                        topStart = if (i == 0) 20.dp else 4.dp, bottomStart = if (i == 0) 20.dp else 4.dp,
                        topEnd = if (i == choices.lastIndex) 20.dp else 4.dp,
                        bottomEnd = if (i == choices.lastIndex) 20.dp else 4.dp,
                    )
                    Box(
                        Modifier.weight(1f).fillMaxHeight()
                            .background(if (active) colors.primary else colors.surfaceContainerHighest, shape)
                            .clearAndSetSemantics {},
                        contentAlignment = Alignment.Center,
                    ) {
                        ItemSprite(item, modifier = Modifier.size(28.dp))
                    }
                }
            }
            if (expanded || moving) {
                val window = LocalWindowInfo.current.containerSize
                val width = with(LocalDensity.current) { (window.width.toDp() - 32.dp).coerceIn(anchorWidth, 420.dp) }
                Popup(
                    popupPositionProvider = TrinketPosition,
                    onDismissRequest = { expanded = false },
                    properties = PopupProperties(focusable = true),
                ) {
                    // Start the flight only once the popup has measured the landing spots.
                    // The original strip remains visible through the first layout pass.
                    LaunchedEffect(expanded, motion) {
                        val target = if (expanded) 1f else 0f
                        if (motion) {
                            if (expanded) withFrameNanos {}
                            progress.animateTo(target, tween(
                                durationMillis = if (expanded) 340 else 210,
                                easing = CubicBezierEasing(0.28f, 0f, 0.24f, 1f),
                            ))
                        } else {
                            progress.snapTo(target)
                        }
                    }
                    TrinketTray(
                        choices, current, anchorWidth, progress.value,
                        modifier = Modifier.width(width).alpha(if (moving) 1f else 0f),
                        onClose = { expanded = false },
                        onPick = { item ->
                            if (expanded && enabled) {
                                expanded = false
                                if (item != current) onSelect(item?.id ?: "none")
                            }
                        },
                    )
                }
            }
        }
    }
}
