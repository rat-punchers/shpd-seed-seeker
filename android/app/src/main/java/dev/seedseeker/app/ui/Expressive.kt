// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.ui.unit.IntSize
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.keyframes
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import kotlin.math.floor

/** Respect the system animation setting for custom motion. */
val LocalMotionEnabled = staticCompositionLocalOf { true }

/** Whether the system animator scale allows motion, read once per context. */
@Composable
fun rememberMotionEnabled(): Boolean {
    val context = LocalContext.current
    return remember(context) { animationsEnabled(context) }
}

/**
 * What has already sprung into view this session. Screens leave composition
 * whenever the user switches tabs; asking here instead of remembering locally
 * keeps a row, floor or chip from replaying its entrance on every return.
 */
class EntranceMemory {
    private val seen = mutableSetOf<Any>()

    /** True the first time [key] is asked about, false ever after. */
    fun firstTime(key: Any): Boolean = seen.add(key)
}

/** The app's entrance memory; a screen shown on its own gets a fresh one. */
val LocalEntranceMemory = staticCompositionLocalOf { EntranceMemory() }

/**
 * The spring for anything that changes a layout's size. Bounce belongs to
 * scale and other transforms only: a size that overshoots drags everything
 * below it up and down while it settles.
 */
val LayoutSizeSpring = spring(
    dampingRatio = Spring.DampingRatioNoBouncy,
    stiffness = 420f,
    visibilityThreshold = IntSize.VisibilityThreshold,
)

/** [LayoutSizeSpring] for fractions of a layout, such as the finder's page split. */
val LayoutFractionSpring = spring<Float>(dampingRatio = Spring.DampingRatioNoBouncy, stiffness = 380f)

/** Squashes a control while it is held, and springs it back on release. */
fun Modifier.pressScale(interactionSource: InteractionSource, pressed: Float = 0.92f): Modifier = composed {
    val isPressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (isPressed) pressed else 1f,
        animationSpec = MaterialTheme.motionScheme.fastSpatialSpec(),
        label = "press-scale",
    )
    this.graphicsLayer {
        scaleX = scale
        scaleY = scale
    }
}

/**
 * "Shouts" when [key] changes after the first composition: a quick swell
 * past full size and a bouncy settle back.
 */
fun Modifier.popOnChange(key: Any?, peak: Float = 1.22f, fireIf: Boolean = true): Modifier = composed {
    val motion = LocalMotionEnabled.current
    val scale = remember { Animatable(1f) }
    var seen by remember { mutableStateOf(false) }
    LaunchedEffect(key) {
        if (!seen) {
            seen = true
            return@LaunchedEffect
        }
        if (!motion || !fireIf) return@LaunchedEffect
        scale.animateTo(peak, tween(90))
        scale.animateTo(1f, spring(dampingRatio = 0.32f, stiffness = 420f))
    }
    this.graphicsLayer {
        scaleX = scale.value
        scaleY = scale.value
    }
}

/** A short horizontal "no!" shake whenever [key] changes after the first composition. */
fun Modifier.shakeOnChange(key: Any?): Modifier = composed {
    val motion = LocalMotionEnabled.current
    val offset = remember { Animatable(0f) }
    var seen by remember { mutableStateOf(false) }
    LaunchedEffect(key) {
        if (!seen) {
            seen = true
            return@LaunchedEffect
        }
        if (!motion) return@LaunchedEffect
        offset.animateTo(0f, keyframes {
            durationMillis = 420
            -12f at 60
            10f at 130
            -7f at 200
            5f at 270
            -2f at 340
        })
    }
    this.graphicsLayer { translationX = offset.value * density }
}

/**
 * Springs a newly composed element into place: it rises a little, grows from
 * slightly small and fades in, [delayMillis] after it arrives. Pass
 * `enabled = false` for elements that were already on screen.
 */
fun Modifier.springEntrance(enabled: Boolean = true, delayMillis: Int = 0, rise: Float = 18f): Modifier = composed {
    val motion = LocalMotionEnabled.current
    val progress = remember { Animatable(if (enabled && motion) 0f else 1f) }
    LaunchedEffect(Unit) {
        if (progress.value < 1f) {
            // Wait on the frame clock rather than a timer, so the pause runs
            // on the same clock as the spring after it.
            if (delayMillis > 0) progress.animateTo(0.0001f, tween(delayMillis))
            progress.animateTo(1f, spring(dampingRatio = 0.62f, stiffness = 260f))
        }
    }
    this.graphicsLayer {
        val p = progress.value
        alpha = p.coerceIn(0f, 1f)
        translationY = (1f - p) * rise * density
        val scale = 0.9f + 0.1f * p
        scaleX = scale
        scaleY = scale
    }
}

/** A dot that pulses a halo around itself — the universal "live" light. */
@Composable
fun PulsingDot(color: Color, modifier: Modifier = Modifier, active: Boolean = true) {
    val motion = LocalMotionEnabled.current && active
    val halo = if (motion) {
        rememberInfiniteTransition(label = "live-dot").animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(tween(1300, easing = LinearEasing)),
            label = "live-halo",
        )
    } else null
    Box(
        modifier.drawBehind {
            val radius = size.minDimension / 2f
            val h = halo?.value
            if (h != null) {
                drawCircle(color.copy(alpha = 0.45f * (1f - h)), radius = radius * (0.6f + 1.2f * h))
            }
            drawCircle(color, radius = radius * 0.55f)
        },
    )
}
