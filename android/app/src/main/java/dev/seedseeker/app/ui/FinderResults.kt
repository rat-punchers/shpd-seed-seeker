// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipData
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.toClipEntry
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.model.SearchState
import dev.seedseeker.app.model.SearchStatus
import dev.seedseeker.app.model.SeedResult
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
internal fun FinderResults(
    results: List<SeedResult>,
    state: LazyListState,
    importNotice: String?,
    status: SearchStatus?,
    isSearching: Boolean,
    onScoutSeed: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    // New rows spring in once; rows already seen stay put when the page turns
    // or the user comes back from another tab.
    val entrances = LocalEntranceMemory.current
    LazyColumn(
        state = state,
        modifier = modifier.fillMaxWidth(),
        contentPadding = PaddingValues(start = 16.dp, top = 4.dp, end = 16.dp, bottom = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        importNotice?.let { notice ->
            item(key = "import-notice") {
                NoticeBanner(
                    text = notice,
                    container = MaterialTheme.colorScheme.secondaryContainer,
                    content = MaterialTheme.colorScheme.onSecondaryContainer,
                    modifier = Modifier.animateItem().springEntrance(),
                )
            }
        }
        if (results.isEmpty()) {
            item(key = "empty") {
                ResultsEmptyState(
                    isSearching = isSearching,
                    impossible = status?.isImpossibleQuery == true,
                    completed = status?.state == SearchState.COMPLETED,
                    modifier = Modifier.animateItem(),
                )
            }
        } else {
            itemsIndexed(results, key = { _, result -> result.seed }) { index, result ->
                val fresh = remember(result.seed) { entrances.firstTime("result:${result.seed}") }
                ResultRow(
                    result = result,
                    rank = index + 1,
                    onScout = { onScoutSeed(result.seed) },
                    modifier = Modifier
                        .animateItem()
                        .springEntrance(enabled = fresh, delayMillis = if (fresh) (index % 12) * 28 else 0),
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ResultRow(result: SeedResult, rank: Int, onScout: () -> Unit, modifier: Modifier = Modifier) {
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    var copied by remember { mutableStateOf(false) }
    LaunchedEffect(copied) {
        if (copied) {
            delay(1600)
            copied = false
        }
    }
    val interaction = remember { MutableInteractionSource() }
    Surface(
        onClick = onScout,
        shape = MaterialTheme.shapes.extraLarge,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        interactionSource = interaction,
        modifier = modifier.fillMaxWidth().pressScale(interaction, pressed = 0.97f),
    ) {
        Row(
            modifier = Modifier.padding(start = 10.dp, top = 6.dp, end = 4.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                "$rank",
                modifier = Modifier.widthIn(min = 28.dp),
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
                maxLines = 1,
            )
            Spacer(Modifier.width(8.dp))
            Row(
                Modifier.weight(1f),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    result.seed,
                    modifier = Modifier.weight(1f, fill = false),
                    autoSize = TextAutoSize.StepBased(9.sp, 19.sp),
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 1.sp,
                    color = MaterialTheme.colorScheme.tertiary,
                    maxLines = 1,
                )
                result.selectedTrinket?.let(ItemCatalog::findById)?.let {
                    Surface(shape = CircleShape, color = MaterialTheme.colorScheme.surfaceContainerHighest) {
                        ItemSprite(it, modifier = Modifier.padding(4.dp).size(18.dp))
                    }
                }
            }
            TextButton(
                onClick = {
                    scope.launch {
                        clipboard.setClipEntry(ClipData.newPlainText("Seed", result.seed).toClipEntry())
                    }
                    copied = true
                },
                shapes = ButtonDefaults.shapes(),
                contentPadding = PaddingValues(horizontal = 10.dp),
            ) {
                AnimatedContent(
                    targetState = copied,
                    transitionSpec = {
                        (scaleIn(spring(0.5f, 500f), initialScale = 0.5f) + fadeIn())
                            .togetherWith(scaleOut(targetScale = 0.5f) + fadeOut())
                            .using(SizeTransform(clip = false))
                    },
                    label = "copy-state",
                ) { done ->
                    if (done) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Filled.Check, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Copied")
                        }
                    } else {
                        Text("Copy")
                    }
                }
            }
            Icon(
                Icons.AutoMirrored.Filled.KeyboardArrowRight,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
