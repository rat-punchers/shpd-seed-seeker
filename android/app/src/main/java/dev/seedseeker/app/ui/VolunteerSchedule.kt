// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.SharedPreferences
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject

internal enum class ScheduleDay(val wire: String, val shortLabel: String) {
    MON("mon", "Mon"),
    TUE("tue", "Tue"),
    WED("wed", "Wed"),
    THU("thu", "Thu"),
    FRI("fri", "Fri"),
    SAT("sat", "Sat"),
    SUN("sun", "Sun"),
    ;

    companion object {
        val ALL: List<ScheduleDay> = entries
        val WEEKDAYS: List<ScheduleDay> = listOf(MON, TUE, WED, THU, FRI)
        val WEEKENDS: List<ScheduleDay> = listOf(SAT, SUN)
        private val byWire = entries.associateBy { it.wire }

        fun fromWire(value: String): ScheduleDay? = byWire[value.trim().lowercase()]
    }
}

/** Recurring local-time volunteering window mirrored from Rust `VolunteerSchedule`. */
internal data class VolunteerSchedule(
    val enabled: Boolean = false,
    val days: List<ScheduleDay> = ScheduleDay.ALL,
    val start: String = "22:00",
    val end: String = "06:00",
) {
    val canonicalDays: List<ScheduleDay>
        get() {
            val present = days.toSet()
            return ScheduleDay.ALL.filter { it in present }
        }

    fun validationError(): String? {
        if (parseTimeMinutes(start) == null) return "Start time must be HH:MM (00:00–23:59)."
        if (parseTimeMinutes(end) == null) return "End time must be HH:MM (00:00–23:59)."
        if (enabled && canonicalDays.isEmpty()) return "Select at least one day for the volunteer schedule."
        return null
    }

    val isValid: Boolean get() = validationError() == null

    fun canonicalized(): VolunteerSchedule {
        val sorted = canonicalDays
        val startMin = parseTimeMinutes(start) ?: (22 * 60)
        val endMin = parseTimeMinutes(end) ?: (6 * 60)
        return VolunteerSchedule(
            enabled = enabled && sorted.isNotEmpty(),
            days = sorted,
            start = formatMinutes(startMin),
            end = formatMinutes(endMin),
        )
    }

    fun summary(): String {
        if (!enabled) return "Always on"
        val sorted = canonicalDays
        val dayLabel = when {
            sorted.size == 7 -> "Every day"
            sorted == ScheduleDay.WEEKDAYS -> "Mon–Fri"
            sorted == ScheduleDay.WEEKENDS -> "Sat–Sun"
            else -> sorted.joinToString(", ") { it.shortLabel }
        }
        val startMin = parseTimeMinutes(start)
        val endMin = parseTimeMinutes(end)
        val range = when {
            start == end -> "all day"
            startMin != null && endMin != null && startMin > endMin -> "$start–$end (+1d)"
            else -> "$start–$end"
        }
        return "$dayLabel · $range"
    }

    fun toJson(): JSONObject = JSONObject()
        .put("enabled", enabled)
        .put("days", JSONArray(canonicalDays.map { it.wire }))
        .put("start", start)
        .put("end", end)

    companion object {
        fun parseTimeMinutes(value: String): Int? {
            val trimmed = value.trim()
            val parts = trimmed.split(':')
            if (parts.size != 2 || parts[0].length != 2 || parts[1].length != 2) return null
            if (!parts[0].all { it in '0'..'9' } || !parts[1].all { it in '0'..'9' }) return null
            val hour = parts[0].toIntOrNull() ?: return null
            val minute = parts[1].toIntOrNull() ?: return null
            return if (hour in 0..23 && minute in 0..59) hour * 60 + minute else null
        }

        fun formatMinutes(minutes: Int): String {
            val normalized = ((minutes % 1440) + 1440) % 1440
            return String.format(Locale.ROOT, "%02d:%02d", normalized / 60, normalized % 60)
        }

        fun fromJson(obj: JSONObject?): VolunteerSchedule {
            if (obj == null) return VolunteerSchedule()
            val rawDays = obj.optJSONArray("days")
            val parsedDays = if (rawDays != null) {
                buildList {
                    for (i in 0 until rawDays.length()) {
                        ScheduleDay.fromWire(rawDays.optString(i))?.let(::add)
                    }
                }
            } else {
                ScheduleDay.ALL
            }
            return VolunteerSchedule(
                enabled = obj.optBoolean("enabled", false),
                days = parsedDays,
                start = obj.optString("start", "22:00"),
                end = obj.optString("end", "06:00"),
            ).canonicalized()
        }
    }
}

internal class VolunteerSchedulePreference(private val preferences: SharedPreferences) {
    fun loadSchedule(): VolunteerSchedule {
        val raw = preferences.getString(SCHEDULE_KEY, null) ?: return VolunteerSchedule()
        return runCatching { VolunteerSchedule.fromJson(JSONObject(raw)) }
            .getOrElse { VolunteerSchedule() }
    }

    fun saveSchedule(schedule: VolunteerSchedule) {
        val clean = schedule.canonicalized()
        preferences.edit().putString(SCHEDULE_KEY, clean.toJson().toString()).apply()
    }

    fun loadWorkers(ceiling: Int): Int {
        val limit = ceiling.coerceAtLeast(1)
        val saved = preferences.getInt(WORKERS_KEY, 0)
        return if (saved > 0) saved.coerceIn(1, limit) else (limit / 2).coerceIn(1, limit)
    }

    fun saveWorkers(count: Int, ceiling: Int): Int {
        val clamped = count.coerceIn(1, ceiling.coerceAtLeast(1))
        preferences.edit().putInt(WORKERS_KEY, clamped).apply()
        return clamped
    }

    companion object {
        internal const val SCHEDULE_KEY = "volunteer_schedule_json"
        internal const val WORKERS_KEY = "guild_volunteer_workers"
    }
}
