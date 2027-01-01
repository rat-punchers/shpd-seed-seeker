// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import kotlin.math.roundToInt
import androidx.compose.foundation.clickable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.draw.rotate
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.FloorFeeling
import dev.seedseeker.app.model.ScoutQuestVariant

/** A Vault branch has its own selector. Mine quests still identify which variant is present. */
internal fun ScoutQuestVariant?.headingLabel(mapOpen: Boolean): String? =
    this?.takeUnless { mapOpen && it == ScoutQuestVariant.VAULT }?.label

/** Shared floor identity and informational badges; metadata wraps on narrow screens. */
@Composable
internal fun FloorHeading(
    depth: Int,
    itemCount: Int,
    modifier: Modifier = Modifier,
    feeling: FloorFeeling? = null,
    questLabel: String? = null,
    farming: Boolean = false,
    mapExpanded: Boolean = false,
    onMapToggle: (() -> Unit)? = null,
    onCloseMap: (() -> Unit)? = null,
) {
    val colors = MaterialTheme.colorScheme
    val region = floorRegionColor(depth)
    Box(
        modifier.fillMaxWidth().heightIn(min = 48.dp).then(
            if (onMapToggle != null) Modifier.clickable(
                role = Role.Button,
                onClickLabel = "${if (mapExpanded) "Hide" else "Show"} floor $depth map",
                onClick = onMapToggle,
            ).semantics { stateDescription = if (mapExpanded) "Map expanded" else "Map collapsed" }
            else Modifier,
        ),
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            FlowRow(
                Modifier.weight(1f),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "FLOOR $depth", style = MaterialTheme.typography.labelLarge, color = colors.surfaceContainerLowest,
                    modifier = Modifier.background(region, CircleShape).padding(horizontal = 12.dp, vertical = 4.dp),
                )
                Text(floorRegion(depth), style = MaterialTheme.typography.titleMedium, color = colors.onSurface)
                if (feeling != null && feeling != FloorFeeling.NONE) {
                    FloorFeelingSprite(feeling)
                }
                questLabel?.let { Text(it, style = MaterialTheme.typography.labelMedium, color = region) }
                if (farming) Text("Garden", style = MaterialTheme.typography.labelMedium, color = colors.primary)
                Text(if (itemCount == 1) "1 item" else "$itemCount items",
                    style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant)
            }
            if (onCloseMap != null) {
                Spacer(Modifier.width(8.dp))
                IconButton(onClick = onCloseMap, modifier = Modifier.size(48.dp)) {
                    Icon(Icons.Filled.Close, "Close map", Modifier.size(20.dp))
                }
            } else if (onMapToggle != null) {
                Spacer(Modifier.width(8.dp))
                // The map chevron turns down as its map unfolds.
                val turn by animateFloatAsState(
                    if (mapExpanded) 90f else 0f,
                    MaterialTheme.motionScheme.fastSpatialSpec(),
                    label = "map-chevron",
                )
                Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, Modifier.rotate(turn),
                    tint = if (mapExpanded) region else colors.onSurfaceVariant)
            }
        }
    }
}

@Composable
private fun FloorFeelingSprite(feeling: FloorFeeling) {
    val context = LocalContext.current
    val atlas = remember(context) {
        context.assets.open("third_party/shattered-pixel-dungeon/dungeon-icons.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
    }
    Canvas(Modifier.size(width = 19.dp, height = 20.dp).semantics {
        contentDescription = "${feeling.label} floor"
    }) {
        drawImage(
            image = atlas,
            srcOffset = IntOffset(16 * feeling.ordinal, 64),
            srcSize = IntSize(15, 16),
            dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt()),
            filterQuality = FilterQuality.None,
        )
    }
}
