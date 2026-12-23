// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.model

import android.content.SharedPreferences

private const val GPU_ACCELERATION_KEY = "gpu_acceleration"
private const val GPU_INTRO_SEEN_KEY = "gpu_intro_seen"

/**
 * Whether this device may use its GPU to search, stored beside
 * [WorkerPreference] in the app's own SharedPreferences.
 *
 * Like the worker count it belongs to the device, not to the query: it never
 * enters a query document, a preset, a results file, a share link or a search
 * checkpoint. It is also only the user's choice, never what the GPU can do: a
 * device without a usable GPU shows the switch off but keeps this as it was.
 */
class GpuPreference(private val preferences: SharedPreferences) {
    /** On until the user turns it off. */
    fun isEnabled(): Boolean = preferences.getBoolean(GPU_ACCELERATION_KEY, true)

    fun saveEnabled(enabled: Boolean) =
        preferences.edit().putBoolean(GPU_ACCELERATION_KEY, enabled).apply()

    /** Whether the first-use note was shown, or made pointless by using the switch. */
    fun isIntroSeen(): Boolean = preferences.getBoolean(GPU_INTRO_SEEN_KEY, false)

    fun saveIntroSeen() = preferences.edit().putBoolean(GPU_INTRO_SEEN_KEY, true).apply()
}
