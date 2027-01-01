// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** Large font scales outgrow a quarter of a phone's width, and a cut-off figure misleads. */
private fun shrinkToFit(style: TextStyle) =
    TextAutoSize.StepBased(minFontSize = style.fontSize / 2, maxFontSize = style.fontSize, stepSize = 0.5.sp)

internal enum class StatHighlight { NONE, GPU, FOUND }

/** One number in the live search panel, big and tabular, with its unit below. */
@Composable
internal fun RowScope.StatTile(
    value: String,
    label: String,
    modifier: Modifier = Modifier,
    highlight: StatHighlight = StatHighlight.NONE,
) {
    val colors = MaterialTheme.colorScheme
    val container = when (highlight) {
        StatHighlight.NONE -> colors.surfaceContainerHigh
        StatHighlight.GPU -> colors.primaryContainer
        StatHighlight.FOUND -> colors.tertiary
    }
    Surface(
        shape = MaterialTheme.shapes.large,
        color = container,
        modifier = modifier.weight(1f).fillMaxHeight(),
    ) {
        Column(
            Modifier.padding(vertical = 6.dp, horizontal = 4.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                value,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                color = when (highlight) {
                    StatHighlight.NONE -> colors.onSurface
                    StatHighlight.GPU -> colors.onPrimaryContainer
                    StatHighlight.FOUND -> colors.onTertiary
                },
                maxLines = 1,
                autoSize = shrinkToFit(MaterialTheme.typography.titleMedium),
            )
            Text(
                label,
                style = MaterialTheme.typography.labelSmall,
                color = when (highlight) {
                    StatHighlight.NONE -> colors.onSurfaceVariant
                    StatHighlight.GPU -> colors.onPrimaryContainer
                    StatHighlight.FOUND -> colors.onTertiary.copy(alpha = 0.8f)
                },
                textAlign = TextAlign.Center,
                maxLines = if (highlight == StatHighlight.GPU) 2 else 1,
                autoSize = shrinkToFit(MaterialTheme.typography.labelSmall),
            )
        }
    }
}
