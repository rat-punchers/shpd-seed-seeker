// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Immutable
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp

/** Ease both ends of a subinterval, including when the tray reverses direction. */
internal fun Float.phase(start: Float, end: Float): Float {
    val t = ((this - start) / (end - start)).coerceIn(0f, 1f)
    return t * t * (3f - 2f * t)
}

@Immutable
internal data class TrinketCell(val x: Dp, val y: Dp, val width: Dp, val height: Dp)

/** The popup and the resting strip use exactly the same insets, gaps and corner radii. */
internal fun stripCell(index: Int, count: Int, anchor: Dp, width: Dp = anchor): TrinketCell {
    val cell = (anchor - 2.dp * (count - 1)) / count
    return TrinketCell(width - anchor + (cell + 2.dp) * index, 4.dp, cell, 40.dp)
}

internal fun trinketShape(index: Int, last: Int, progress: Float): RoundedCornerShape {
    val start = lerp(if (index == 0) 20.dp else 4.dp, 16.dp, progress)
    val end = lerp(if (index == last) 20.dp else 4.dp, 16.dp, progress)
    return RoundedCornerShape(start, end, end, start)
}

/** Both windows draw the identical strip while its seams join or separate. */
internal const val StripHandoff = 0.05f

/** The tiles, notch and footer all follow the same reversible path. */
internal class TrayFrame(
    val progress: Float,
    anchor: Dp,
    width: Dp,
    destinations: List<TrinketCell>,
) {
    // Join the strip's seams before spreading the four faces apart.
    val travel = ((progress - StripHandoff) / (1 - StripHandoff)).coerceIn(0f, 1f)
    private val firstRow = destinations.first().y
    // With two rows, separate vertically before any tiles can cross horizontally.
    val spread = if (destinations.last().y == firstRow) travel else travel.phase(0.30f, 1f)
    val cells = destinations.mapIndexed { i, end ->
        val start = stripCell(i, destinations.size, anchor, width)
        val drop = if (end.y == firstRow) 0.dp else {
            lerp(start.height + 2.dp, end.y - firstRow, spread) * travel.phase(0f, 0.30f)
        }
        TrinketCell(
            lerp(start.x, end.x, spread), lerp(start.y, firstRow, travel) + drop,
            lerp(start.width, end.width, spread), lerp(start.height, end.height, spread),
        )
    }
    val lastEdge = cells.last().let { it.y + it.height }
    val footer = spread.phase(0.40f, 1f)
}

/**
 * The backing starts inside the strip. Its top follows the first row until the
 * tiles make room for a header, then the curved notch opens behind them. Its
 * lower edge follows the last row, unfolding only as the footer is revealed.
 */
internal class TrayShape(private val anchor: Dp, private val frame: TrayFrame) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density) = with(density) {
        val width = size.width
        val inset = (width - anchor.toPx()).coerceAtLeast(0f)
        val top = 4.dp.toPx() * (1 - frame.travel)
        val edge = frame.lastEdge.toPx()
        val bottom = edge + (size.height - edge) * frame.footer
        val left = inset * (1 - frame.spread)
        val stem = left + (inset - left) * frame.travel.phase(0.46f, 0.96f)
        val radius = minOf(20.dp.toPx(), (width - stem) / 2, (bottom - top) / 2)
        val shoulder = top + 48.dp.toPx() * frame.travel
        val outer = minOf(radius, (stem - left) / 2, (bottom - shoulder - radius).coerceAtLeast(0f))
        val inner = minOf(radius, (stem - left) / 2, (shoulder - top - radius).coerceAtLeast(0f))
        // Cubic quarter circles match the round caps of the strip at the handoff.
        val k = 0.5522848f
        val c = radius * (1 - k)
        val rtl = layoutDirection == LayoutDirection.Rtl
        fun x(value: Float) = if (rtl) width - value else value
        Outline.Generic(Path().apply {
            moveTo(x(stem + radius), top)
            lineTo(x(width - radius), top)
            cubicTo(x(width - c), top, x(width), top + c, x(width), top + radius)
            lineTo(x(width), bottom - radius)
            cubicTo(x(width), bottom - c, x(width - c), bottom, x(width - radius), bottom)
            lineTo(x(left + radius), bottom)
            cubicTo(x(left + c), bottom, x(left), bottom - c, x(left), bottom - radius)
            if (stem > left) {
                lineTo(x(left), shoulder + outer)
                cubicTo(x(left), shoulder + outer * (1 - k), x(left + outer * (1 - k)), shoulder, x(left + outer), shoulder)
                lineTo(x(stem - inner), shoulder)
                cubicTo(x(stem - inner * (1 - k)), shoulder, x(stem), shoulder - inner * (1 - k), x(stem), shoulder - inner)
            }
            lineTo(x(stem), top + radius)
            cubicTo(x(stem), top + c, x(stem + c), top, x(stem + radius), top)
            close()
        })
    }
}
