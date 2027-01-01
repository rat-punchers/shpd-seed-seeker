// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.unit.dp
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialShapes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asComposePath
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.translate
import androidx.graphics.shapes.Morph
import androidx.graphics.shapes.RoundedPolygon
import androidx.graphics.shapes.toPath
import kotlin.math.cos
import kotlin.math.floor

internal fun groupedRowShape(first: Boolean = false, last: Boolean = false) = RoundedCornerShape(
    topStart = if (first) 28.dp else 4.dp, topEnd = if (first) 28.dp else 4.dp,
    bottomStart = if (last) 28.dp else 4.dp, bottomEnd = if (last) 28.dp else 4.dp,
)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
object SeekerShapes {
    val Seed: RoundedPolygon get() = MaterialShapes.Cookie9Sided
    val Match: RoundedPolygon get() = MaterialShapes.SoftBurst

    /** A calm cycle for idle "waiting for you" illustrations. */
    val Idle: List<RoundedPolygon>
        get() = listOf(
            MaterialShapes.Cookie9Sided,
            MaterialShapes.Clover4Leaf,
            MaterialShapes.Puffy,
            MaterialShapes.Gem,
            MaterialShapes.Flower,
        )

    /** A punchier cycle for "working on it" moments. */
    val Busy: List<RoundedPolygon>
        get() = listOf(
            MaterialShapes.SoftBurst,
            MaterialShapes.Cookie9Sided,
            MaterialShapes.Pentagon,
            MaterialShapes.Pill,
            MaterialShapes.Sunny,
            MaterialShapes.Cookie4Sided,
            MaterialShapes.Oval,
        )

    /** Small sparkle silhouettes a celebration throws. */
    val Sparkles: List<RoundedPolygon>
        get() = listOf(
            MaterialShapes.Sunny,
            MaterialShapes.Clover4Leaf,
            MaterialShapes.SoftBurst,
            MaterialShapes.Cookie4Sided,
            MaterialShapes.Heart,
        )
}

/** Fills [polygon] (normalised to a unit square) across [size], turned by [degrees]. */
internal fun polygonPath(polygon: RoundedPolygon, size: Size, degrees: Float = 0f): Path =
    scaled(polygon.toPath(), size, degrees)

private fun morphPath(morph: Morph, progress: Float, size: Size, degrees: Float = 0f): Path =
    scaled(morph.toPath(progress, android.graphics.Path()), size, degrees)

private fun scaled(path: android.graphics.Path, size: Size, degrees: Float): Path {
    val matrix = android.graphics.Matrix()
    matrix.setScale(size.width, size.height)
    if (degrees != 0f) matrix.preRotate(degrees, 0.5f, 0.5f)
    path.transform(matrix)
    return path.asComposePath()
}

/**
 * Content set on an expressive polygon. With [spinMillis] the backdrop turns
 * a full revolution in that time while the content stays upright, which is
 * how the app says "alive" without saying "busy".
 */
@Composable
fun ShapeBackdrop(
    polygon: RoundedPolygon,
    color: Color,
    modifier: Modifier = Modifier,
    spinMillis: Int? = null,
    content: @Composable BoxScope.() -> Unit = {},
) {
    val motion = LocalMotionEnabled.current
    val rotation = if (spinMillis != null && motion) {
        val transition = rememberInfiniteTransition(label = "backdrop-spin")
        transition.animateFloat(
            initialValue = 0f,
            targetValue = 360f,
            animationSpec = infiniteRepeatable(tween(spinMillis, easing = LinearEasing)),
            label = "backdrop-rotation",
        )
    } else null
    Box(
        // The outline is built once per size; a spin only rotates it.
        modifier.drawWithCache {
            val path = polygonPath(polygon, size)
            onDrawBehind { rotate(rotation?.value ?: 0f) { drawPath(path, color) } }
        },
        contentAlignment = androidx.compose.ui.Alignment.Center,
        content = content,
    )
}

/**
 * A backdrop that never stops changing shape: it holds each of [shapes],
 * then springs into the next, turning as it goes when [turning] (for busy
 * states). Frozen on the first shape when motion is off.
 */
@Composable
fun MorphingBackdrop(
    shapes: List<RoundedPolygon>,
    color: Color,
    modifier: Modifier = Modifier,
    stepMillis: Int = 1400,
    turning: Boolean = false,
    content: @Composable BoxScope.() -> Unit = {},
) {
    val motion = LocalMotionEnabled.current
    val morphs = remember(shapes) { shapes.indices.map { Morph(shapes[it], shapes[(it + 1) % shapes.size]) } }
    val clock = if (motion) {
        rememberInfiniteTransition(label = "morph-cycle").animateFloat(
            initialValue = 0f,
            targetValue = shapes.size.toFloat(),
            animationSpec = infiniteRepeatable(tween(stepMillis * shapes.size, easing = LinearEasing)),
            label = "morph-clock",
        )
    } else null
    Box(
        modifier.drawBehind {
            val t = clock?.value ?: 0f
            val index = floor(t).toInt().coerceIn(0, morphs.lastIndex)
            val local = t - index
            // Hold, then an overshooting spring-like ease into the next shape.
            val progress = springEase(((local - 0.45f) / 0.55f).coerceIn(0f, 1f))
            val path = morphPath(morphs[index], progress.coerceIn(0f, 1f), size)
            rotate(if (turning) t * 72f else 0f) { drawPath(path, color) }
        },
        contentAlignment = androidx.compose.ui.Alignment.Center,
        content = content,
    )
}

/** An underdamped ease: overshoots a touch past 1 and settles, like a spring. */
internal fun springEase(x: Float): Float {
    if (x <= 0f) return 0f
    if (x >= 1f) return 1f
    val decay = kotlin.math.exp(-6f * x)
    return 1f - decay * cos(x * 9f)
}

/** Paints [polygon] into the square at [topLeft] with side [side], turned by [degrees]. */
fun DrawScope.drawPolygon(polygon: RoundedPolygon, topLeft: Offset, side: Float, color: Color, degrees: Float = 0f) {
    val path = polygonPath(polygon, Size(side, side), degrees)
    translate(topLeft.x, topLeft.y) { drawPath(path, color) }
}
