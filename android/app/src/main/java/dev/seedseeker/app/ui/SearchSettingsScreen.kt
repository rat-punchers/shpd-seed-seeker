// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Place
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.Warning
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.*
import kotlin.math.roundToInt

/** Query values remain owned by the app, so every change is saved before navigating back. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun SearchSettingsScreen(
    query: PresetQuery,
    enabled: Boolean,
    challengesEnabled: Boolean,
    workerCount: Int,
    workerCeiling: Int,
    gpu: GpuSetting,
    onQueryChange: (PresetQuery) -> Unit,
    onWorkerCountChange: (Int) -> Unit,
    onGpuChange: (Boolean) -> Unit,
    onGpuRetry: () -> Unit,
    onBack: () -> Unit,
) {
    val scrollBehavior = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()
    var chooseQuest by remember { mutableStateOf(false) }
    var chooseFloor by remember { mutableStateOf(false) }
    Scaffold(
        modifier = Modifier.nestedScroll(scrollBehavior.nestedScrollConnection),
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            LargeFlexibleTopAppBar(
                title = { Text("Search settings", fontWeight = FontWeight.ExtraBold) },
                subtitle = {
                    Text(
                        scopeSummaryText(query.maximumDepth, query.requireBlacksmith, query.excludeBlacksmithRewards,
                            query.wandmakerQuest, query.challenges),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                },
                navigationIcon = {
                    IconButton(onClick = onBack, shapes = IconButtonDefaults.shapes()) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                    }
                },
                scrollBehavior = scrollBehavior,
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = MaterialTheme.colorScheme.background,
                    scrolledContainerColor = MaterialTheme.colorScheme.background,
                ),
            )
        },
    ) { padding ->
        Box(Modifier.fillMaxSize().padding(padding), contentAlignment = Alignment.TopCenter) {
            Column(
                Modifier.widthIn(max = 680.dp).fillMaxWidth()
                    .verticalScroll(rememberScrollState()).testTag("search-settings-scroll")
                    .padding(start = 16.dp, end = 16.dp, bottom = 28.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (!enabled) SettingsNotice("Stop the search to change its other settings.")

                SettingsGroupTitle("Dungeon", MaterialShapes.Gem, Icons.Filled.Place)
                SearchSettingsCard {
                    SearchSliderHeading("Max floor", "${query.maximumDepth}")
                    FilledTonalButton(onClick = { chooseFloor = true }, enabled = enabled) {
                        Text("Choose floor · ${floorRegion(query.maximumDepth)}")
                    }
                    Slider(
                        value = floorLimitIndex(query.maximumDepth).toFloat(),
                        onValueChange = {
                            val index = it.roundToInt().coerceIn(0, FLOOR_LIMIT_OPTIONS.lastIndex)
                            onQueryChange(query.copy(maximumDepth = FLOOR_LIMIT_OPTIONS[index]))
                        },
                        valueRange = 0f..FLOOR_LIMIT_OPTIONS.lastIndex.toFloat(),
                        steps = FLOOR_LIMIT_OPTIONS.size - 2,
                        colors = searchSliderColors(),
                        enabled = enabled,
                        modifier = Modifier.semantics {
                            contentDescription = "Max floor"
                            stateDescription = "Floor ${query.maximumDepth}"
                        },
                    )
                }

                SettingsGroupTitle("Rooms and feelings", MaterialShapes.Flower, Icons.Filled.Home)
                SearchSettingsCard {
                    FarmingFloorsSection(query.floorRequirements, enabled,
                        onToggle = { onQueryChange(query.toggleFarmingFloor(it)) },
                        onRemove = { depth -> onQueryChange(query.copy(
                            floorRequirements = query.floorRequirements.filterNot { it.depth == depth })) })
                }
                query.floorRequirements.floorValidationProblem(query.maximumDepth)?.let { SettingsNotice(it) }

                SettingsGroupTitle("Quests and items", MaterialShapes.Sunny, Icons.Filled.Star)
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    SearchSettingSwitch(
                        title = "AutoTrinket",
                        supporting = "Applies a helpful trinket at +3 at the first brewing opportunity. Keeps it only when the match needs it.",
                        checked = query.autoApplyTrinket, enabled = enabled,
                        onCheckedChange = { onQueryChange(query.copy(autoApplyTrinket = it)) },
                        shape = settingRowShape(first = true),
                    )
                    Surface(onClick = { chooseQuest = true }, enabled = enabled,
                        color = MaterialTheme.colorScheme.surfaceContainerHigh, shape = settingRowShape()) {
                        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                Text("Wandmaker quest", style = MaterialTheme.typography.titleMedium)
                                Text(query.wandmakerQuest?.label ?: "Any quest",
                                    color = MaterialTheme.colorScheme.tertiary, style = MaterialTheme.typography.bodyLarge)
                            }
                            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, contentDescription = null,
                                tint = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                    val blacksmithGuaranteed = query.maximumDepth >= ScoutQuestGiver.BLACKSMITH.depths.last
                    SearchSettingSwitch(
                        title = "Blacksmith reachable",
                        supporting = if (blacksmithGuaranteed) "Already included at this floor limit." else "Reach the Blacksmith within your floor limit.",
                        checked = blacksmithGuaranteed || query.requireBlacksmith,
                        enabled = enabled && !blacksmithGuaranteed,
                        onCheckedChange = { onQueryChange(query.copy(requireBlacksmith = it)) },
                        shape = settingRowShape(),
                    )
                    SearchSettingSwitch(
                        title = "Exclude smith rewards",
                        supporting = "Items may not come from the 2,000-favor Smith trade.",
                        checked = query.excludeBlacksmithRewards, enabled = enabled,
                        onCheckedChange = { onQueryChange(query.copy(excludeBlacksmithRewards = it)) },
                        shape = settingRowShape(last = true),
                    )
                }

                if (workerCeiling > 1 || gpu.visible) {
                    SettingsGroupTitle("Performance", MaterialShapes.SoftBurst, Icons.Filled.Build)
                }
                if (workerCeiling > 1) {
                    SearchSettingsCard {
                        val shown = workerCount.coerceIn(1, workerCeiling)
                        SearchSliderHeading("Workers", "$shown / $workerCeiling")
                        WorkerShortcuts(shown, workerCeiling, enabled, onWorkerCountChange)
                        Slider(
                            value = shown.toFloat(),
                            onValueChange = { onWorkerCountChange(it.roundToInt().coerceIn(1, workerCeiling)) },
                            valueRange = 1f..workerCeiling.toFloat(), steps = workerCeiling - 2, enabled = enabled,
                            colors = searchSliderColors(),
                            modifier = Modifier.semantics {
                                contentDescription = "Workers"
                                stateDescription = "$shown of $workerCeiling cores"
                            },
                        )
                    }
                }
                if (gpu.visible) {
                    // Applies at once, so a running search does not lock it.
                    SearchSettingSwitch(
                        title = GPU_SETTING_TITLE,
                        supporting = GPU_SETTING_HELP,
                        status = gpu.status,
                        checked = gpu.checked, enabled = gpu.available,
                        onCheckedChange = onGpuChange,
                        shape = settingRowShape(first = true, last = true),
                    )
                    if (gpu.canRetry) {
                        TextButton(onClick = onGpuRetry, modifier = Modifier.padding(start = 8.dp)) { Text(GPU_RETRY_LABEL) }
                    }
                }

                SettingsGroupTitle("Challenges · ${Integer.bitCount(query.challenges)} on", MaterialShapes.SoftBoom, Icons.Filled.Warning)
                Text("Used for both searches and scouting.",
                    style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 8.dp, bottom = 8.dp))
                if (!challengesEnabled) SettingsNotice("Challenges can be changed after the current search or scout stops.")
                if (query.challenges != 0) TextButton(
                    enabled = enabled && challengesEnabled, onClick = { onQueryChange(query.copy(challenges = 0)) },
                ) { Text("Clear challenges") }
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Challenge.entries.forEachIndexed { index, challenge ->
                        SearchSettingSwitch(
                            title = challenge.displayName,
                            supporting = if (challenge.changesLevelGeneration) "Changes level generation" else "No effect on seed content",
                            checked = query.challenges and challenge.bit != 0,
                            enabled = enabled && challengesEnabled,
                            onCheckedChange = { checked -> onQueryChange(query.copy(challenges =
                                if (checked) query.challenges or challenge.bit else query.challenges and challenge.bit.inv())) },
                            shape = settingRowShape(first = index == 0, last = index == Challenge.entries.lastIndex),
                        )
                    }
                }
            }
        }
    }
    if (chooseFloor && enabled) FloorSheet(
        title = "Search through floor", floors = FLOOR_LIMIT_OPTIONS, current = query.maximumDepth,
        onSelect = { chooseFloor = false; onQueryChange(query.copy(maximumDepth = it)) },
        onDismiss = { chooseFloor = false },
    )
    if (chooseQuest) AlertDialog(
        onDismissRequest = { chooseQuest = false },
        icon = {
            ShapeBackdrop(MaterialShapes.Flower, MaterialTheme.colorScheme.tertiaryContainer, Modifier.size(52.dp)) {
                Icon(Icons.Filled.Star, contentDescription = null, tint = MaterialTheme.colorScheme.onTertiaryContainer)
            }
        },
        title = { Text("Wandmaker quest") },
        text = {
            Column(Modifier.selectableGroup().verticalScroll(rememberScrollState())) {
                (listOf(null) + WandmakerQuest.entries).forEach { quest ->
                    Row(
                        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.medium)
                            .selectable(selected = query.wandmakerQuest == quest, enabled = enabled,
                                role = Role.RadioButton, onClick = {
                                    onQueryChange(query.copy(wandmakerQuest = quest))
                                    chooseQuest = false
                                }).padding(vertical = 14.dp, horizontal = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = query.wandmakerQuest == quest, onClick = null, enabled = enabled)
                        Text(quest?.label ?: "Any quest", modifier = Modifier.padding(start = 12.dp),
                            style = MaterialTheme.typography.bodyLarge)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = { chooseQuest = false }) { Text("Cancel") } },
    )
}
