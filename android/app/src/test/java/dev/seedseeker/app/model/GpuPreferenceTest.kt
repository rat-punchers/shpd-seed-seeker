// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.model

import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.engine.QueryDocument
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Like the worker count, the GPU switch belongs to the device: on by default, and in no document a query travels in. */
class GpuPreferenceTest {
    init { PackagedCatalog.install() }

    @Test fun anUntouchedDeviceUsesTheGpuAndHasNotSeenTheNote() {
        val preference = GpuPreference(MemoryPreferences())
        assertTrue(preference.isEnabled())
        assertFalse(preference.isIntroSeen())
    }

    @Test fun choicesRoundTripUnderTheirOwnKeys() {
        val preferences = MemoryPreferences()
        val preference = GpuPreference(preferences)
        preference.saveEnabled(false)
        assertFalse(GpuPreference(preferences).isEnabled())
        assertFalse("the switch alone does not mark the note", GpuPreference(preferences).isIntroSeen())
        preference.saveIntroSeen()
        preference.saveEnabled(true)
        assertTrue(GpuPreference(preferences).isEnabled())
        assertTrue(GpuPreference(preferences).isIntroSeen())
        assertEquals(setOf("gpu_acceleration", "gpu_intro_seen"), preferences.all.keys)
    }

    @Test fun theSwitchNeverEntersAQueryDocumentPresetShareLinkOrExport() {
        val preferences = MemoryPreferences()
        GpuPreference(preferences).apply { saveEnabled(false); saveIntroSeen() }
        val request = SearchRequest(
            requirements = listOf(ItemRequirement(1, ItemCatalog.wands.first { it.id == "wand_frost" }, 2)),
            maximumDepth = 14,
        )
        val query = request.toPresetQuery()
        PresetStorage(preferences).apply {
            save(listOf(QueryPreset(id = "p", name = "Preset", query = query)))
            saveCurrentQuery(query)
        }
        val shared = DeepLink.decode(checkNotNull(DeepLink.extractCode(DeepLink.encodeLink(query))))
        val documents = listOf(
            String(QueryDocument.encode(request), Charsets.UTF_8),
            ResultsExport.encode(query, listOf("AAA-AAA-BUH"), "test"),
            ResultsExport.queryDocument(query),
            ResultsExport.encodeQuery(shared).toString(),
        ) + preferences.all.filterKeys { !it.startsWith("gpu_") }.values.map { it.toString() }
        assertTrue(documents.any { it.contains("Preset") })
        for (document in documents) assertFalse(document, document.contains("gpu", ignoreCase = true))
        assertFalse("storing queries leaves the switch alone", GpuPreference(preferences).isEnabled())
    }
}
