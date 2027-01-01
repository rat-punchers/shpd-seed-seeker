// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp

internal enum class Destination { FINDER, SCOUT, COMMUNITY, SETTINGS, SEARCH_SETTINGS, ABOUT }

private class Tab(val destination: Destination, val label: String, val active: ImageVector, val inactive: ImageVector)

private val tabs = listOf(
    Tab(Destination.FINDER, "Finder", Icons.Filled.Search, Icons.Outlined.Search),
    Tab(Destination.SCOUT, "Scout", Icons.Filled.Place, Icons.Outlined.Place),
    Tab(Destination.COMMUNITY, "Community", Icons.Filled.Share, Icons.Outlined.Share),
)

/** Use actual window width, including in split screen and freeform windows. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun NavigationFrame(
    current: Destination,
    onSelect: (Destination) -> Unit,
    searching: Boolean,
    found: Int,
    helping: Boolean,
    scoutCollapse: () -> Float,
    content: @Composable () -> Unit,
) {
    val topLevel = tabs.any { it.destination == current }
    val colors = MaterialTheme.colorScheme
    BoxWithConstraints(Modifier.fillMaxSize().background(colors.background)) {
        val useRail = maxWidth >= 600.dp
        val showBar = topLevel && !useRail
        Row {
            if (useRail && topLevel) {
                NavigationRail(containerColor = colors.surfaceContainer) {
                    Column(
                        Modifier.verticalScroll(rememberScrollState()).padding(vertical = 12.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        tabs.forEach { tab ->
                            NavigationRailItem(
                                selected = current == tab.destination,
                                onClick = { onSelect(tab.destination) },
                                icon = { TabIcon(tab, current, searching, found, helping) },
                                label = { Text(tab.label) },
                                colors = NavigationRailItemDefaults.colors(
                                    selectedIconColor = colors.onPrimaryContainer,
                                    selectedTextColor = colors.onSurface,
                                    indicatorColor = colors.primaryContainer,
                                ),
                            )
                        }
                    }
                }
            }
            Column(Modifier.weight(1f).fillMaxHeight()) {
                // The compact bar already clears system navigation. With a rail, keep
                // the Finder's bottom action above the system's own bar.
                val systemBars = when {
                    showBar -> Modifier.consumeWindowInsets(WindowInsets.navigationBars.only(WindowInsetsSides.Bottom))
                    topLevel -> Modifier.windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Bottom))
                    else -> Modifier
                }
                Box(Modifier.weight(1f).fillMaxWidth().then(systemBars)) { content() }
                AnimatedVisibility(
                    visible = showBar,
                    enter = expandVertically(expandFrom = Alignment.Top) + slideInVertically { it },
                    exit = shrinkVertically(shrinkTowards = Alignment.Top) + slideOutVertically { it },
                ) {
                    val inset = WindowInsets.navigationBars.getBottom(LocalDensity.current)
                    val collapse = { if (current == Destination.SCOUT) scoutCollapse() else 0f }
                    Box(Modifier.slideAway(collapse, keep = inset)) {
                        ShortNavigationBar(containerColor = colors.surfaceContainer) {
                            tabs.forEach { tab ->
                                ShortNavigationBarItem(
                                    selected = current == tab.destination,
                                    onClick = { onSelect(tab.destination) },
                                    icon = { TabIcon(tab, current, searching, found, helping) },
                                    label = { Text(tab.label) },
                                    colors = ShortNavigationBarItemDefaults.colors(
                                        selectedIconColor = colors.onPrimaryContainer,
                                        selectedTextColor = colors.onSurface,
                                        selectedIndicatorColor = colors.primaryContainer,
                                    ),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TabIcon(tab: Tab, current: Destination, searching: Boolean, found: Int, helping: Boolean) {
    val selected = current == tab.destination
    val iconScale by animateFloatAsState(
        targetValue = if (selected) 1.1f else 1f,
        animationSpec = if (LocalMotionEnabled.current) tween(160) else snap(),
        label = "tab-icon-size",
    )
    val colors = MaterialTheme.colorScheme
    BadgedBox(
        badge = {
            if (searching && tab.destination == Destination.FINDER) {
                Badge(containerColor = colors.tertiary, contentColor = colors.onTertiary, modifier = Modifier.popOnChange(found)) {
                    Text(if (found > 999) "999+" else "$found")
                }
            } else if (helping && tab.destination == Destination.COMMUNITY) {
                Badge(containerColor = colors.tertiary, contentColor = colors.onTertiary)
            }
        },
    ) {
        Icon(
            if (selected) tab.active else tab.inactive, contentDescription = null,
            modifier = Modifier.graphicsLayer {
                scaleX = iconScale
                scaleY = iconScale
            },
        )
    }
}
