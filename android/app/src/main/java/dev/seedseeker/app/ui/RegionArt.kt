// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import kotlin.math.floor

// Original 16 × 12 landmarks. Use whole device pixels to keep the edges
// crisp at any density, including when the region buttons share odd widths.
private val landmarks = listOf(
    listOf(
        ".....######.....",
        "...##++++++##...",
        "..#+..####..+#..",
        ".#+..#....#..+#.",
        ".#..#......#..#.",
        ".#..#..++..#..#.",
        ".#..#..++..#..#.",
        ".#..#......#..#.",
        "##..#..##..#..##",
        "....++####++....",
        ".++####..####++.",
        "..##..++++..##..",
    ),
    listOf(
        "################",
        "+#+++++##+++++#+",
        ".#..#..##..#..#.",
        ".#..#..##..#..#.",
        ".#..#..##..#..#.",
        ".#..######.#..#.",
        "######..########",
        ".#..######.#..#.",
        ".#..#....#.#..#.",
        ".#..######.#..#.",
        ".#..#..##..#..#.",
        "################",
    ),
    listOf(
        ".........#......",
        "........#+#.....",
        ".......#+++#....",
        "..#....#+++#..##",
        ".#+#..#+++#..#+#",
        ".#++#.#+++#.#++#",
        "..#++##++#.#++#.",
        "..#++#+###.#+#..",
        "...#++##..#+#...",
        "....##++##+#....",
        "...##########...",
        ".##+++####+++##.",
    ),
    listOf(
        ".......##.......",
        "......####......",
        "..#..######..#..",
        ".###...##...###.",
        "#####.####.#####",
        ".#+#.######.#+#.",
        ".#+#.#+##+#.#+#.",
        ".##############.",
        ".##+########+##.",
        ".##+##+..+##+##.",
        ".#####....#####.",
        "######....######",
    ),
    listOf(
        ".........#......",
        "........##......",
        "....#..##+#.....",
        "....####++#..#..",
        "...###++++####..",
        "..###+++#++#+#..",
        "..##+++##++++##.",
        ".##+++#..#+++##.",
        ".##++#...#+++#..",
        "..##+#....#+##..",
        "...###....###...",
        ".....#....#.....",
    ),
)

@Composable
internal fun RegionArt(depth: Int, ink: Color, modifier: Modifier) {
    val image = landmarks[((depth - 1) / 5).coerceIn(landmarks.indices)]
    Canvas(modifier) {
        val scale = floor(minOf(size.width / 16f, size.height / 12f))
        val x = floor((size.width - scale * 16f) / 2f)
        val y = floor((size.height - scale * 12f) / 2f)
        image.forEachIndexed { row, line ->
            line.forEachIndexed { column, pixel ->
                if (pixel != '.') {
                    drawRect(
                        if (pixel == '#') ink else ink.copy(alpha = ink.alpha * 0.45f),
                        Offset(x + column * scale, y + row * scale),
                        Size(scale, scale),
                    )
                }
            }
        }
    }
}
