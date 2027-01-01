// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.EditorSheet
import dev.seedseeker.app.model.ItemRequirement
import dev.seedseeker.app.model.RequirementEditor
import dev.seedseeker.app.model.SheetChange
import dev.seedseeker.app.model.SheetSave

private enum class SheetStep { ITEM, DETAILS }

/**
 * The requirement editor. It draws the shared core's form for [sheet] —
 * which controls show, what they offer, their ranges, labels, section labels
 * and help texts, the chip a save would produce, and why the draft cannot be
 * saved — and sends every control the user moves back to the core as a
 * change; the draft is the core's and stays opaque here. The sheet's own are
 * its dialog chrome: its two steps, its titles, its buttons, the headings of
 * its pickers and mode pickers, and its sliders' names.
 *
 * Save stores the draft onto [rows], the list as it is now, a new row taking
 * its key from [nextKey] on. [onSaved] gets what the save stored — the list
 * and the chip it landed in — for the caller to adopt; a save the editor
 * refuses keeps the sheet open on its reasons.
 *
 * [onPickResin] is where the Arcane Resin choice leads when the sheet offers
 * it: the query's resin has a sheet of its own.
 *
 * [onRemove], given for an existing chip, takes it off the board from here: the
 * board's chips flow across lines, so a tap is the sure way to reach one, and
 * the editor a tap opens is where its removal lives besides the drop zone.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun RequirementSheet(
    sheet: EditorSheet,
    rows: List<ItemRequirement>,
    nextKey: Long? = null,
    onDismiss: () -> Unit,
    onSaved: (SheetSave.Saved) -> Unit,
    onRemove: (() -> Unit)? = null,
    onPickResin: (() -> Unit)? = null,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val edited = rememberEditedSheet(sheet)
    val form = edited.sheet.form
    var searching by rememberSaveable(sheet.draft) { mutableStateOf(false) }
    var step by rememberSaveable(sheet.draft) {
        mutableStateOf(if (sheet.form.adding) SheetStep.ITEM else SheetStep.DETAILS)
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        sheetGesturesEnabled = false,
        dragHandle = null,
        containerColor = MaterialTheme.colorScheme.surface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .fillMaxHeight(0.94f)
                .navigationBarsPadding()
                .padding(bottom = 12.dp),
        ) {
            Row(
                modifier = Modifier.padding(start = if (step == SheetStep.DETAILS) 8.dp else 20.dp, end = 8.dp, top = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (step == SheetStep.DETAILS) {
                    IconButton(onClick = { step = SheetStep.ITEM }) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back")
                    }
                }
                Text(
                    when {
                        form.blanket -> if (form.adding) "Add blanket requirement" else "Edit blanket requirement"
                        form.adding -> "Add requirement"
                        form.inCluster -> "Edit alternative"
                        else -> "Edit requirement"
                    },
                    modifier = Modifier.weight(1f),
                    style = if (step == SheetStep.ITEM) MaterialTheme.typography.titleLarge else MaterialTheme.typography.titleMedium,
                    maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
                if (step == SheetStep.ITEM && !form.blanket) {
                    if (searching) TextButton(onClick = { searching = false }) { Text("Browse") }
                    else IconButton(onClick = { searching = true }) { Icon(Icons.Filled.Search, "Find an item") }
                }
                IconButton(onClick = onDismiss) { Icon(Icons.Filled.Close, "Close") }
            }

            // Steps slide past each other like pages: forward to the details,
            // back to the item picker.
            AnimatedContent(
                targetState = step,
                transitionSpec = {
                    val forward = targetState == SheetStep.DETAILS
                    val spatial = spring<IntOffset>(dampingRatio = 0.85f, stiffness = 420f)
                    (slideInHorizontally(spatial) { if (forward) it / 2 else -it / 2 } + fadeIn(tween(200)))
                        .togetherWith(slideOutHorizontally(spatial) { if (forward) -it / 2 else it / 2 } + fadeOut(tween(120)))
                },
                modifier = Modifier.weight(1f),
                label = "sheet-step",
            ) { shownStep ->
                Column(Modifier.fillMaxSize()) {
                    when (shownStep) {
                        SheetStep.ITEM -> if (searching) {
                            SearchCatalog(edited) {
                                searching = false
                                step = SheetStep.DETAILS
                            }
                        } else ItemStep(form, edited::change, onPickResin, onNext = { step = SheetStep.DETAILS })

                        SheetStep.DETAILS -> RequirementDetails(
                            form, edited.notice, edited::change, onRemove,
                            onSave = { edited.save(rows, nextKey, onSaved) },
                        )
                    }
                }
            }
        }
    }
}

/**
 * An open sheet as the user edits it: every control moved goes to the
 * requirement editor, and the sheet it answers replaces [sheet]. A save the
 * editor refuses comes back the same way, with its reasons in the form.
 */
@Stable
internal class EditedSheet(opened: EditorSheet) {
    var sheet by mutableStateOf(opened)
        private set

    /** Why the editor could not answer the last request; null once it does. */
    var notice by mutableStateOf<String?>(null)
        private set

    fun choose(match: CatalogSearch.Match): Boolean =
        runCatching { RequirementEditor.change(match.family.draft, SheetChange.item(match.item.id)) }
            .onSuccess { sheet = it; notice = null }
            .onFailure { notice = "This item is unavailable. Choose a different item." }
            .isSuccess

    fun change(change: SheetChange) {
        runCatching { RequirementEditor.change(sheet.draft, change) }
            .onSuccess {
                sheet = it
                notice = null
            }
            .onFailure { notice = it.message ?: "The requirement editor could not answer." }
    }

    /** Saves onto [rows]; [onSaved] gets what was stored, while a refused draft stays open. */
    fun save(rows: List<ItemRequirement>, nextKey: Long?, onSaved: (SheetSave.Saved) -> Unit) {
        runCatching { RequirementEditor.save(sheet.draft, rows, nextKey) }
            .onSuccess { result ->
                notice = null
                when (result) {
                    is SheetSave.Saved -> onSaved(result)
                    is SheetSave.Refused -> sheet = result.sheet
                }
            }
            .onFailure { notice = it.message ?: "The requirement could not be saved." }
    }

    companion object {
        val Saver = listSaver<EditedSheet, String>(
            save = { listOf(it.sheet.draft, it.sheet.formJson) },
            restore = { (draft, form) -> EditedSheet(EditorSheet(draft, form)) },
        )
    }
}

/** [opened] as the user edits it, kept in saved state as the editor's draft and form. */
@Composable
internal fun rememberEditedSheet(opened: EditorSheet): EditedSheet =
    rememberSaveable(opened.draft, saver = EditedSheet.Saver) { EditedSheet(opened) }
