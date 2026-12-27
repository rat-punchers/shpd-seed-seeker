// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.model

import dev.seedseeker.app.catalog.PackagedCatalog
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class ExtraCopiesTest {
    init { PackagedCatalog.install() }

    @Test fun extraCopiesSurviveEditingSavingAndSharing() {
        val original = ResultsExport.decodeQuery(JSONObject("""
            {"requirements":[
                {"item":"wand_disintegration","upgrade":4},
                {"item":"wand_disintegration"},
                {"item":"wand_disintegration"},
                {"kind":"wand","upgrade":{"at_least":1}}
            ]}
        """))
        val rows = original.requirements
        val opened = RequirementEditor.open(rows, key = rows.last().key)
        assertTrue(opened.form.allowExtraCopies.visible)
        assertFalse(opened.form.allowExtraCopies.value)
        val changed = RequirementEditor.change(opened.draft, SheetChange.allowExtraCopies(true))
        val saved = RequirementEditor.save(changed.draft, rows) as SheetSave.Saved
        assertEquals(rows.dropLast(1) + rows.last().copy(allowExtraCopies = true), saved.rows)
        val query = original.copy(requirements = saved.rows!!)
        val board = RequirementEditor.view(query.requirements)
        assertEquals(2, board.ordinaryCount)
        assertEquals(3, board.items.first().chips.single().stack.count)
        assertTrue(board.items.last().chips.single().trailingTags.any { it.text == "Copies OK" })
        assertEquals(query, ResultsExport.decodeQuery(ResultsExport.encodeQuery(query)))
        assertEquals(query, DeepLink.decode(DeepLink.encodeLink(query)))
        assertEquals(query, ResultsExport.decode(ResultsExport.encode(query, listOf("AAA-AAA-AAS"), "test")).query)
        val storage = PresetStorage(MemoryPreferences())
        storage.saveCurrentQuery(query)
        assertEquals(query, storage.loadCurrentQuery())
        storage.save(listOf(QueryPreset(id = "mage", name = "Mage", query = query)))
        assertEquals(query, storage.load().single().query)
        val reopened = RequirementEditor.open(storage.loadCurrentQuery()!!.requirements, key = rows.last().key)
        assertTrue(reopened.form.allowExtraCopies.value)
        val reset = RequirementEditor.change(reopened.draft, SheetChange.allowExtraCopies(false))
        assertEquals(rows, (RequirementEditor.save(reset.draft, query.requirements) as SheetSave.Saved).rows)
    }

    @Test fun rejectsInvalidCopyOptions() {
        for (value in listOf("null", "1", "\"true\"")) {
            assertThrows(IllegalArgumentException::class.java) {
                ResultsExport.decodeQuery(JSONObject("""{"requirements":[{"kind":"wand","allow_extra_copies":$value}]}"""))
            }
        }
    }
}
