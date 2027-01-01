// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.translate
import androidx.graphics.shapes.RoundedPolygon
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import kotlin.random.Random

/**
 * Throws a burst of expressive sparkles out of this element every time
 * [level] rises after the first composition — never when it falls, so a
 * cleared list or a restarted search stays quiet. The sparkles are drawn over
 * the element and may spill past its edges; nothing is measured or placed.
 */
fun Modifier.celebrate(level: Int, colors: List<Color>, count: Int = 16, reach: Float = 64f): Modifier = composed {
    val motion = LocalMotionEnabled.current
    val progress = remember { Animatable(1f) }
    var previous by remember { mutableIntStateOf(level) }
    var seed by remember { mutableIntStateOf(0) }
    val sparkles = remember { SeekerShapes.Sparkles }
    LaunchedEffect(level) {
        val rose = level > previous
        previous = level
        if (!rose || !motion) return@LaunchedEffect
        seed++
        progress.snapTo(0f)
        progress.animateTo(1f, tween(900, easing = LinearEasing))
    }
    val particles = remember(seed) {
        val random = Random(seed * 7919 + 17)
        List(count) {
            Particle(
                angle = (it.toFloat() / count) * 2f * PI.toFloat() + random.nextFloat() * 0.5f,
                distance = 0.55f + random.nextFloat() * 0.6f,
                size = 5f + random.nextFloat() * 7f,
                spin = (random.nextFloat() - 0.5f) * 540f,
                color = colors[it % colors.size],
                shape = sparkles[random.nextInt(sparkles.size)],
            )
        }
    }
    this.drawWithContent {
        drawContent()
        val p = progress.value
        if (p < 1f) drawBurst(particles, p, reach * density)
    }
}

private class Particle(
    val angle: Float,
    val distance: Float,
    val size: Float,
    val spin: Float,
    val color: Color,
    val shape: RoundedPolygon,
)

private fun DrawScope.drawBurst(particles: List<Particle>, p: Float, reach: Float) {
    // Ease out: fast launch, drifting stop, with a little gravity at the end.
    val travel = 1f - (1f - p) * (1f - p) * (1f - p)
    val center = Offset(size.width / 2f, size.height / 2f)
    val radiusX = size.width / 2f
    val radiusY = size.height / 2f
    for (particle in particles) {
        val dx = cos(particle.angle)
        val dy = sin(particle.angle)
        val x = center.x + dx * (radiusX * 0.6f + reach * particle.distance * travel)
        val y = center.y + dy * (radiusY * 0.6f + reach * particle.distance * travel) + p * p * reach * 0.35f
        val grow = if (p < 0.15f) p / 0.15f else 1f - ((p - 0.15f) / 0.85f)
        val side = particle.size * density * grow.coerceIn(0f, 1f)
        if (side <= 0.5f) continue
        val path = polygonPath(particle.shape, Size(side, side))
        translate(x - side / 2f, y - side / 2f) {
            rotate(particle.spin * p, pivot = Offset(side / 2f, side / 2f)) {
                drawPath(path, particle.color.copy(alpha = (1f - p * p).coerceIn(0f, 1f)))
            }
        }
    }
}

/** The celebration palette: the game's own gold, upgrade green, teal and a curse-free pink. */
val CelebrationColors = listOf(
    Color(0xFFFFFF55),
    Color(0xFF83FC64),
    Color(0xFF58C2B4),
    Color(0xFFFF88C2),
    Color(0xFFB388FF),
)
