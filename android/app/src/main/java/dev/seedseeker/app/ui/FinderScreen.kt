// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.retain.RetainedEffect
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import dev.seedseeker.app.model.ArcaneResinFilter
import dev.seedseeker.app.model.BoardEdit
import dev.seedseeker.app.model.BoardView
import dev.seedseeker.app.model.FloorRequirement
import dev.seedseeker.app.model.ItemRequirement
import dev.seedseeker.app.model.QueryPreset
import dev.seedseeker.app.model.SearchStatus
import dev.seedseeker.app.model.SeedResult
import dev.seedseeker.app.model.WandmakerQuest

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun FinderScreen(
    cluster: ControllerSession = remember { ControllerSession() },
    helperSession: HelperSession? = null,
    requirements: List<ItemRequirement>,
    /** The requirement editor's board of [requirements]. */
    board: BoardView,
    maximumDepth: Int,
    onLimitChange: (Int) -> Unit,
    autoApplyTrinket: Boolean,
    floorRequirements: List<FloorRequirement>,
    arcaneResin: Int,
    arcaneResinAuto: Boolean = false,
    arcaneResinFilter: ArcaneResinFilter,
    requireBlacksmith: Boolean,
    excludeBlacksmithRewards: Boolean,
    wandmakerQuest: WandmakerQuest?,
    challenges: Int,
    presets: List<QueryPreset>,
    /** Draw the board's chips at their smaller size. */
    compactChips: Boolean,
    results: List<SeedResult>,
    resultsState: LazyListState = rememberLazyListState(),
    /** The run's full collection size; `results` lists at most the display cap. */
    foundCount: Int,
    status: SearchStatus?,
    seedsPerSecond: Double,
    /** [gpuScreeningText] while the GPU is speeding up this search, otherwise null. */
    gpuScreening: String? = null,
    elapsedSeconds: Long,
    isSearching: Boolean,
    restoring: Boolean = false,
    isPreparing: Boolean = false,
    refinePhase: RefinePhase?,
    refineProgress: RefineProgress?,
    error: String?,
    snackbarHostState: SnackbarHostState,
    onAbout: () -> Unit,
    onSettings: () -> Unit,
    onSearchSettings: () -> Unit,
    onApplyPreset: (QueryPreset) -> Unit,
    onSavePreset: (String) -> Unit,
    onDeletePreset: (QueryPreset) -> Unit,
    onEditResin: () -> Unit,
    onRemoveResin: () -> Unit,
    onAdd: (Boolean) -> Unit,
    /** Opens the editor on the row with this key. */
    onEdit: (Long) -> Unit,
    onBoardChange: (BoardEdit) -> Unit,
    /** The chip a save landed in, which the board brings into view once, then reports through [onBoardFocused]. */
    boardFocus: Long? = null,
    onBoardFocused: () -> Unit = {},
    /** Why the query cannot run yet, shown in the header; null when it is runnable. */
    validationMessage: String?,
    onSearch: () -> Unit,
    onCancel: () -> Unit,
    canExportResults: Boolean,
    canClearResults: Boolean,
    importNotice: String?,
    onExportResults: () -> Unit,
    onImportResults: () -> Unit,
    onImportClipboard: () -> Unit,
    onClearResults: () -> Unit,
    onShareQuery: () -> Unit,
    /** Copies the query's JSON document; false when it could not be copied. */
    onCopyQuery: () -> Boolean,
    onScoutSeed: (String) -> Unit,
    onOpenEnvironments: (() -> Unit)? = null,
    bottomBar: @Composable () -> Unit,
) {
    var showPresets by remember { mutableStateOf(false) }
    var helper by retainHelperPanel()
    fun openEnvironments() {
        if (onOpenEnvironments != null) {
            onOpenEnvironments()
        } else if (helper == null) {
            helper = HelperSession()
        }
    }
    // Loading a checkpoint locks edits, but does not start a search or open empty results.
    val locked = restoring || isSearching
    // Compact windows show one page at a time. Nothing here is
    // chosen by hand first — starting a search turns to the results it will
    // fill, a new query (edited, from a preset, or from a shared link) turns
    // back to the board it lands on, and the collapsed header at the top or
    // bottom edge turns the page the other way. Effects run in this order, so a
    // file import, which brings a query *and* its seeds, settles on the seeds.
    var showResults by remember { mutableStateOf(results.isNotEmpty()) }
    // A run's own findings never turn the page: the start of the run turned it
    // once, and a reader who turns it back to the board stays there while seeds
    // land, since the bar at the bottom counts them anyway. Only seeds arriving
    // from outside a run — an import — turn the page by themselves. The flag
    // outlives the run by a frame, so the last batch of a finishing search,
    // which may land in the same frame as the run ending, is covered too.
    var runOwnsResults by remember { mutableStateOf(false) }
    LaunchedEffect(requirements, arcaneResin, arcaneResinAuto, arcaneResinFilter, floorRequirements) { showResults = false }
    LaunchedEffect(results) { if (results.isNotEmpty() && !runOwnsResults) showResults = true }
    LaunchedEffect(isSearching) {
        if (isSearching) {
            showResults = true
            runOwnsResults = true
        } else {
            runOwnsResults = false
        }
    }
    val hasResin = arcaneResinAuto || arcaneResin > 0
    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        snackbarHost = {
            SnackbarHost(snackbarHostState) { data ->
                Snackbar(data, shape = MaterialTheme.shapes.large, modifier = Modifier.springEntrance(rise = 24f))
            }
        },
        topBar = {
            FinderTopBar(
                locked = locked,
                hasQuery = requirements.isNotEmpty() || floorRequirements.isNotEmpty() || hasResin,
                canExportResults = canExportResults,
                canClearResults = canClearResults,
                onPresets = { showPresets = true },
                onSettings = onSettings,
                onAbout = onAbout,
                openEnvironments = ::openEnvironments,
                onShareQuery = onShareQuery,
                onCopyQuery = onCopyQuery,
                onExportResults = onExportResults,
                onImportResults = onImportResults,
                onImportClipboard = onImportClipboard,
                onClearResults = {
                    showResults = false
                    onClearResults()
                },
            )
        },
        bottomBar = {
            Column {
                ControllerEntry(cluster, ::openEnvironments)
                helperSession?.let { HelperEntry(it, ::openEnvironments) }
                SearchActionBar(
                    canSearch = !locked && validationMessage == null,
                    status = status,
                    seedsPerSecond = seedsPerSecond,
                    gpuScreening = gpuScreening,
                    elapsedSeconds = elapsedSeconds,
                    refineProgress = refineProgress,
                    isSearching = isSearching,
                    isPreparing = isPreparing,
                    foundCount = foundCount,
                    onSearch = {
                        showResults = true
                        onSearch()
                    },
                    onCancel = onCancel,
                )
                bottomBar()
            }
        },
    ) { scaffoldPadding ->
        FinderPanes(
            board = board,
            foundCount = foundCount,
            status = status,
            isSearching = isSearching,
            refinePhase = refinePhase,
            error = error,
            showResults = showResults,
            onPage = { showResults = it },
            modifier = Modifier.fillMaxSize().padding(scaffoldPadding),
            query = { modifier ->
                QueryPage(
                    floorRequirements = floorRequirements,
                    requirements = requirements,
                    board = board,
                    maximumDepth = maximumDepth,
                    autoApplyTrinket = autoApplyTrinket,
                    arcaneResin = arcaneResin,
                    arcaneResinAuto = arcaneResinAuto,
                    requireBlacksmith = requireBlacksmith,
                    excludeBlacksmithRewards = excludeBlacksmithRewards,
                    wandmakerQuest = wandmakerQuest,
                    challenges = challenges,
                    isSearching = locked,
                    validationMessage = validationMessage,
                    compactChips = compactChips,
                    onEditResin = onEditResin,
                    onRemoveResin = onRemoveResin,
                    onAdd = onAdd,
                    onEdit = onEdit,
                    onBoardChange = onBoardChange,
                    boardFocus = boardFocus,
                    onBoardFocused = onBoardFocused,
                    onSearchSettings = onSearchSettings,
                    onLimitChange = onLimitChange,
                    presets = presets,
                    onApplyPreset = onApplyPreset,
                    onManagePresets = { showPresets = true },
                    modifier = modifier,
                )
            },
            results = { modifier ->
                FinderResults(results, resultsState, importNotice, status, isSearching, onScoutSeed, modifier)
            },
        )
    }

    if (onOpenEnvironments == null) {
        helper?.let { session ->
            RetainedEffect(session) { onRetire { session.close() } }
            EnvironmentsSheet(
                session,
                cluster,
                isSearching,
                onDismiss = {
                    session.close()
                    if (helper === session) helper = null
                },
            )
        }
    }
    if (showPresets) {
        PresetsDialog(
            presets = presets,
            onApplyPreset = onApplyPreset,
            onSavePreset = onSavePreset,
            onDeletePreset = onDeletePreset,
            onDismiss = { showPresets = false },
        )
    }
}
