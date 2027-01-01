// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterExitState
import androidx.compose.animation.core.animateDp
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt

@Composable
internal fun WorkerSlider(
    label: String,
    workers: Int,
    ceiling: Int,
    enabled: Boolean = true,
    colors: SliderColors = SliderDefaults.colors(),
    onChange: (Int) -> Unit,
) {
    val shown = workers.coerceIn(1, ceiling.coerceAtLeast(1))
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        SearchSliderHeading(label, shown, " / $ceiling")
        if (ceiling > 1) {
            Slider(
                value = shown.toFloat(),
                onValueChange = { onChange(it.roundToInt().coerceIn(1, ceiling)) },
                valueRange = 1f..ceiling.toFloat(),
                steps = ceiling - 2,
                enabled = enabled,
                colors = colors,
                modifier = Modifier.semantics {
                    contentDescription = label
                    stateDescription = "$shown of $ceiling cores"
                },
            )
        }
    }
}

@Composable
internal fun SearchSliderHeading(title: String, value: Int, suffix: String = "") {
    Row(
        Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(title, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, fontSize = 18.sp)
        ProvideTextStyle(MaterialTheme.typography.headlineSmall.copy(
            color = MaterialTheme.colorScheme.tertiary, fontWeight = FontWeight.ExtraBold,
        )) {
            RollingCount(value, suffix)
        }
    }
}

/** Only the changing number moves. TalkBack always sees the complete, current value. */
@Composable
internal fun RollingCount(count: Int, suffix: String) {
    if (!LocalMotionEnabled.current) {
        Text("$count$suffix")
        return
    }
    Row(Modifier.clearAndSetSemantics { text = AnnotatedString("$count$suffix") }) {
        AnimatedContent(
            targetState = count,
            modifier = Modifier.clipToBounds(),
            contentAlignment = Alignment.CenterEnd,
            transitionSpec = {
                val direction = if (targetState > initialState) 1 else -1
                (slideInVertically(tween(180)) { it * direction } + fadeIn(tween(150)))
                    .togetherWith(slideOutVertically(tween(180)) { -it * direction } + fadeOut(tween(150)))
            },
            label = "rolling-count",
        ) { shown ->
            // Compose falls back to the slide and fade on devices without render effects.
            val blur by transition.animateDp(transitionSpec = { tween(180) }, label = "digit-blur") {
                if (it == EnterExitState.Visible) 0.dp else 3.dp
            }
            Text("$shown", modifier = Modifier.blur(blur / 2, blur))
        }
        if (suffix.isNotEmpty()) Text(suffix)
    }
}
