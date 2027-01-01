// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import java.text.NumberFormat

@Composable
internal fun ClusterSummary(status: ControllerStatus) {
    val colors = MaterialTheme.colorScheme
    Surface(shape = MaterialTheme.shapes.large, color = colors.secondaryContainer) {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(
                status.summary, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold, color = colors.onSurface,
            )
            ScanCounts(status.total, total = true)
            when {
                status.waiting -> Text("Enable this device or an online helper to continue.")
                status.device.rate > 0 || status.peers.any { it.metrics.rate > 0 } -> ClusterBalance(status)
                status.searching -> Text("Waiting for scan rates")
                status.online -> Text("Start a search in Finder when you’re ready.", style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}

/** Fall back to rows for long localized counts. Never abbreviate a match count. */
@Composable
internal fun ScanCounts(metrics: ScanMetrics, total: Boolean = false) {
    val numbers = remember { NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 } }
    val data = listOf(
        "Seeds/s" to numbers.format(metrics.rate),
        "Tested" to numbers.format(metrics.tested),
        "Matches" to numbers.format(metrics.matches),
    )
    val colors = MaterialTheme.colorScheme
    val labelStyle = MaterialTheme.typography.labelLarge.copy(
        color = if (total) colors.onSecondaryContainer else colors.onSurfaceVariant,
    )
    val valueStyle = (if (total) MaterialTheme.typography.headlineSmall else MaterialTheme.typography.titleMedium)
        .copy(fontWeight = FontWeight.Bold, fontFeatureSettings = "tnum")
    val measure = rememberTextMeasurer()
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val cell = with(LocalDensity.current) { (constraints.maxWidth - 24.dp.roundToPx()) / 3 }
        val columns = data.all { (label, value) ->
            measure.measure(label, labelStyle, softWrap = false).size.width <= cell &&
                measure.measure(value, valueStyle, softWrap = false).size.width <= cell
        }
        @Composable fun MetricValue(label: String, count: String) {
            val style = if (columns) valueStyle else valueStyle.copy(
                fontSize = MaterialTheme.typography.titleMedium.fontSize,
                lineHeight = MaterialTheme.typography.titleMedium.lineHeight,
            )
            Text(count, style = style, color = if (label == "Matches") colors.tertiary else colors.onSurface)
        }
        if (columns) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                for ((label, count) in data) {
                    Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}) {
                        Text(label, style = labelStyle)
                        MetricValue(label, count)
                    }
                }
            }
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                for ((label, count) in data) {
                    FlowRow(
                        Modifier.fillMaxWidth().semantics(mergeDescendants = true) {},
                        horizontalArrangement = Arrangement.SpaceBetween,
                        itemVerticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(label, style = labelStyle)
                        MetricValue(label, count)
                    }
                }
            }
        }
    }
}
