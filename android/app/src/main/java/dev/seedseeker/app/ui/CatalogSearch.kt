// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.model.*

/** Each result carries the engine draft that offered it. The editor is untouched until a tap. */
internal class CatalogSearch(source: EditorSheet) {
    class Match(val family: EditorSheet, val item: CatalogItem, val label: String)

    private val options = source.form.category.options.flatMap { category ->
        val selected = if (source.form.category.value == category.value) source else {
            RequirementEditor.change(source.draft, SheetChange.category(category.value))
        }
        val weapons = selected.form.weaponType
        val family = if (weapons.visible && weapons.value != "any") {
            RequirementEditor.change(selected.draft, SheetChange.weaponType("any"))
        } else selected
        family.form.item.options.mapNotNull { option ->
            val item = option.value?.takeUnless { it == SheetChange.ARCANE_RESIN }?.let(ItemCatalog::findById)
            item?.let { Match(family, it, option.label) }
        }
    }

    fun matching(query: String): List<Match> {
        val words = query.split(' ').filter(String::isNotBlank)
        return options.filter { hit -> words.all { hit.label.contains(it, ignoreCase = true) } }
    }
}

@Composable
internal fun ColumnScope.SearchCatalog(edited: EditedSheet, onChoose: () -> Unit) {
    val field = remember { FocusRequester() }
    val focus = LocalFocusManager.current
    var query by rememberSaveable { mutableStateOf("") }
    val source = edited.sheet
    val index = remember(source) { runCatching { CatalogSearch(source) }.getOrNull() }
    val matches = remember(query, index) { index?.matching(query).orEmpty() }
    LaunchedEffect(Unit) { field.requestFocus() }
    fun choose(match: CatalogSearch.Match) {
        if (edited.choose(match)) {
            focus.clearFocus()
            onChoose()
        }
    }
    OutlinedTextField(
        value = query,
        onValueChange = { query = it },
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).focusRequester(field),
        label = { Text("Search all items") },
        singleLine = true,
        leadingIcon = { Icon(Icons.Filled.Search, null) },
        shape = MaterialTheme.shapes.extraLarge,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { matches.firstOrNull()?.let(::choose) }),
    )
    if (index == null || matches.isEmpty()) {
        Box(Modifier.fillMaxWidth().weight(1f).padding(22.dp), contentAlignment = Alignment.Center) {
            Text(if (index == null) "Couldn’t load the catalog. Browse by category instead." else "No matching items")
        }
    } else {
        edited.notice?.let { ClusterError(it) }
        key(query) {
            LazyVerticalGrid(
                columns = GridCells.Adaptive(98.dp), modifier = Modifier.fillMaxWidth().weight(1f),
                contentPadding = PaddingValues(16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(matches, key = { it.item.id }) { hit ->
                    ItemTile(hit.item, hit.label, source.form.item.value == hit.item.id) { choose(hit) }
                }
            }
        }
    }
}
