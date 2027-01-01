// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.CatalogItem

/** The scouted catalyst offers four choices. "none" clears an automatic or manual selection. */
@Composable
internal fun TrinketPicker(
    offers: List<CatalogItem>,
    selectedTrinket: String?,
    enabled: Boolean,
    onSelect: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    if (offers.isEmpty()) return
    val current = offers.firstOrNull { it.id == selectedTrinket }
    var expanded by remember(offers, selectedTrinket, enabled) { mutableStateOf(false) }
    Box(modifier) {
        TextButton(
            enabled = enabled,
            onClick = { expanded = true },
            modifier = Modifier.heightIn(min = 48.dp).semantics {
                contentDescription = "Choose trinket"
                stateDescription = current?.let { "${it.name}, applied +3" } ?: "No trinket"
            },
        ) {
            Text(
                current?.name ?: "No trinket", modifier = Modifier.weight(1f, fill = false),
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            Icon(Icons.Filled.KeyboardArrowDown, null, Modifier.size(18.dp))
        }
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            (listOf(null) + offers.take(4)).forEach { offer ->
                val active = current?.id == offer?.id
                DropdownMenuItem(
                    text = { Text(offer?.name ?: "No trinket") },
                    onClick = {
                        expanded = false
                        if (!active) onSelect(offer?.id ?: "none")
                    },
                    trailingIcon = if (active) ({ Icon(Icons.Filled.Check, null) }) else null,
                    modifier = Modifier.semantics { selected = active },
                )
            }
        }
    }
}
