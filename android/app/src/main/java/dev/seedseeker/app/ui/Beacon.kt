// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlin.math.floor
import kotlin.math.sqrt

internal enum class Scene { TOWER, BALLOON, CAMP }

/** An original pixel landscape. Right-align the beacon so the text can grow
 * independently on small displays and at large font scales. */
@Composable
internal fun Beacon(
    title: String, subtitle: String, night: Boolean = true, eyebrow: String? = null,
    scene: Scene = if (night) Scene.TOWER else Scene.BALLOON,
) {
    val ink = if (night) Color(0xff102632) else Color(0xff302037)
    Box(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.extraLarge)
            .background(ink).heightIn(min = 112.dp),
        contentAlignment = Alignment.CenterStart,
    ) {
        BeaconSky(night, scene, Modifier.matchParentSize())
        Box(Modifier.matchParentSize().background(Brush.horizontalGradient(
            0f to ink, .4f to ink.copy(alpha = .98f), .68f to ink.copy(alpha = .82f),
            .78f to ink.copy(alpha = 0f),
        )))
        Column(
            Modifier.fillMaxWidth(.68f).padding(start = 18.dp, end = 4.dp, top = 16.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            if (eyebrow != null) Text(
                eyebrow, style = MaterialTheme.typography.labelMedium,
                color = if (night) Color(0xff80ebce) else Color(0xffffc384),
            )
            Text(
                title, Modifier.semantics { heading() }, color = Color.White,
                style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold,
            )
            Text(subtitle, color = Color(0xffe0e5ef), style = MaterialTheme.typography.bodySmall)
        }
    }
}

@Composable
private fun BeaconSky(night: Boolean, scene: Scene, modifier: Modifier) {
    Canvas(modifier) {
        val sky = if (night) listOf(0xff152443, 0xff215469, 0xff41a699, 0xfff3dfac)
            else listOf(0xff322546, 0xff80445e, 0xffff8c6b, 0xffffdd8e)
        drawRect(Brush.verticalGradient(sky.map { Color(it) }))
        val unit = floor(minOf(size.width / 110, size.height / 44)).coerceAtLeast(1f)
        fun block(x: Int, y: Int, w: Int, h: Int, color: Color) {
            drawRect(color, Offset(size.width - x * unit, size.height - y * unit), Size(w * unit, h * unit))
        }
        val dark = Color(0xff111a2f)
        val wall = if (night) Color(0xff253957) else Color(0xff482943)
        val ridge = if (night) Color(0xff295064) else Color(0xff7b4656)
        val lamp = Color(0xffffdb89)
        val shine = Color(0xfffff2ca)
        val signal = if (night) Color(0xffff886b) else Color(0xff7ff3d8)
        repeat(30) { i ->
            block((i * 29 + 1) % 70, 21 + i * 17 % 23, 1, 1, shine.copy(alpha = .62f))
        }
        for (i in -5..5) {
            val r = sqrt(29f - i * i).toInt()
            block(32 + r, 29 + i, 2 * r + 1, 1, shine)
        }
        repeat(5) { i ->
            block(48 - i * 7, 26 - i * 2, 6 + i % 3 * 3, 1, shine.copy(alpha = .42f))
        }
        for (x in 0..72) {
            val h = 9 + kotlin.math.abs(10 - x % 20) + (x * 31 % 3)
            block(x, h, 1, h, ridge)
            val height = 3 + (x * 5 % 4) + kotlin.math.abs(15 - x % 30) / 2
            block(x, height, 1, height, wall)
        }
        when (scene) {
            Scene.TOWER -> {
                // Tower on the crag, with a copper roof and pennant.
                block(22, 24, 10, 19, dark)
                block(21, 23, 6, 15, wall)
                block(23, 21, 12, 2, dark)
                block(23, 25, 12, 2, dark)
                repeat(6) { i ->
                    block(24 - i, 26 + i, 14 - 2 * i, 1, dark)
                    block(23 - i, 26 + i, 6 - i, 1, Color(0xffbd564c))
                }
                block(18, 38, 1, 7, dark)
                block(17, 38, 6, 3, signal)
                block(13, 37, 5, 3, signal)
                for (x in listOf(20, 16)) {
                    block(x, 23, 2, 2, shine)
                    block(x, 17, 1, 3, lamp)
                }
            }
            Scene.BALLOON -> {
                // A little courier balloon, rigging silhouetted against the valley.
                block(19, 16, 6, 4, dark)
                block(18, 15, 4, 1, lamp)
                for (x in listOf(19, 14)) block(x, 22, 1, 6, dark)
                for (y in -8..8) {
                    val half = sqrt(73f - y * y).toInt()
                    block(16 + half, 30 + y, 2 * half + 1, 1, dark)
                    if (half > 1) block(15 + half, 30 + y, 2 * half - 1, 1, Color(0xff47afaa))
                    val band = half / 3
                    block(16 + band, 30 + y, 1 + 2 * band, 1, signal)
                }
                block(19, 22, 7, 2, dark)
                block(17, 20, 2, 2, lamp)
                block(22, 33, 2, 2, shine)
            }
            Scene.CAMP -> {
                // A tent on the ridge with a lit entrance and sparks rising from the fire.
                for (i in 0..12) {
                    block(19 + i, 26 - i, 7 + 2 * i, 1, dark)
                    if (i > 0) {
                        block(18 + i, 26 - i, 6, 1, Color(0xffdf7052))
                        block(14 + i, 26 - i, 2 * i - 1, 1, Color(0xffffb166))
                    }
                    if (i >= 4) {
                        val door = (i - 4) / 2
                        block(13 + door, 26 - i, 2 * door + 1, 1, dark)
                        if (door > 0) block(12 + door, 26 - i, 2 * door - 1, 1, lamp)
                    }
                }
                block(32, 14, 7, 2, dark)
                block(31, 17, 5, 3, Color(0xfff47045))
                block(30, 20, 2, 5, lamp)
                block(29, 21, 1, 2, shine)
                block(32, 24, 1, 1, lamp)
                block(29, 26, 1, 1, shine)
            }
        }
        for (x in 0..52) {
            val h = if (scene == Scene.CAMP && x <= 33) 13
                else (12 - kotlin.math.abs(x - 17) / 2 + x % 2).coerceAtLeast(3)
            block(x, h, 1, h, dark)
        }
        val trees = if (scene == Scene.CAMP) listOf(3 to 14, 36 to 20, 39 to 14)
            else listOf(4 to 17, 8 to 12, 29 to 14, 35 to 16, 41 to 12)
        for ((x, h) in trees) {
            for (y in 3..h) {
                val w = ((h - y) / 3 - (y % 4) / 2).coerceAtLeast(0)
                block(x + w, y, 2 * w + 1, 1, dark)
            }
        }
    }
}
