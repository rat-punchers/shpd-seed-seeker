// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.model

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The GPU switch is on by default, and stored apart from whether its note was seen. */
class GpuPreferenceTest {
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
}
