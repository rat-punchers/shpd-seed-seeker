// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

/** A rounded, tinted message line: import notices, search errors and validation problems. */
@Composable
internal fun NoticeBanner(
    text: String,
    container: Color,
    content: Color,
    modifier: Modifier = Modifier,
    icon: Boolean = false,
) {
    Surface(shape = MaterialTheme.shapes.large, color = container, modifier = modifier.fillMaxWidth()) {
        Row(Modifier.padding(horizontal = 14.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            if (icon) {
                Icon(Icons.Filled.Warning, contentDescription = null, tint = content, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(10.dp))
            }
            Text(text, style = MaterialTheme.typography.bodySmall, color = content)
        }
    }
}

/**
 * Nothing to list yet. Idle, a slowly morphing seal invites a search; while a
 * search runs the seal turns into a busier, faster shape-shifter; a query no
 * seed can ever satisfy gets a spiky warning instead.
 */
@Composable
internal fun ResultsEmptyState(isSearching: Boolean, impossible: Boolean, completed: Boolean, modifier: Modifier = Modifier) {
    val message = when {
        isSearching -> "0 matches yet."
        impossible -> "Impossible query. No seed can satisfy this combination of requirements."
        completed -> "0 matches."
        else -> "No results — run a search."
    }
    val hint = when {
        isSearching -> "Combing the dungeon, floor by floor. Matches appear here the moment they surface."
        impossible -> "Loosen a requirement, or raise the floor limit, and try again."
        completed -> "Every seed was checked. Try relaxing an upgrade or effect."
        else -> "Tap Search and every match will land here, ready to scout."
    }
    Column(
        modifier.fillMaxWidth().padding(top = 28.dp, bottom = 16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        AnimatedContent(
            targetState = Triple(isSearching, impossible, completed),
            transitionSpec = {
                (scaleIn(spring(0.55f, 300f), initialScale = 0.6f) + fadeIn())
                    .togetherWith(scaleOut(targetScale = 0.6f) + fadeOut())
                    .using(SizeTransform(clip = false))
            },
            label = "empty-illustration",
        ) { (searching, isImpossible, _) ->
            when {
                isImpossible -> ShapeBackdrop(
                    MaterialShapes.SoftBoom,
                    MaterialTheme.colorScheme.errorContainer,
                    Modifier.size(96.dp),
                ) {
                    Icon(
                        Icons.Filled.Warning,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.onErrorContainer,
                        modifier = Modifier.size(36.dp),
                    )
                }
                searching -> MorphingBackdrop(
                    shapes = SeekerShapes.Busy,
                    color = MaterialTheme.colorScheme.primaryContainer,
                    modifier = Modifier.size(104.dp),
                    stepMillis = 650,
                    turning = true,
                ) {
                    Icon(
                        Icons.Filled.Search,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.onPrimaryContainer,
                        modifier = Modifier.size(38.dp),
                    )
                }
                else -> MorphingBackdrop(
                    shapes = SeekerShapes.Idle,
                    color = MaterialTheme.colorScheme.surfaceContainerHigh,
                    modifier = Modifier.size(104.dp),
                    stepMillis = 2400,
                ) {
                    Icon(
                        Icons.Filled.Search,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.size(38.dp),
                    )
                }
            }
        }
        Spacer(Modifier.height(18.dp))
        Text(
            message,
            style = MaterialTheme.typography.titleMedium,
            textAlign = TextAlign.Center,
            color = if (impossible) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            hint,
            style = MaterialTheme.typography.bodyMedium,
            textAlign = TextAlign.Center,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = 24.dp),
        )
    }
}
