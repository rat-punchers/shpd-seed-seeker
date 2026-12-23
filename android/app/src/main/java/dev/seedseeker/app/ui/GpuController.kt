// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.seedseeker.app.engine.GpuInfo
import dev.seedseeker.app.engine.GpuMode
import dev.seedseeker.app.engine.GpuState
import dev.seedseeker.app.engine.GpuStatus
import dev.seedseeker.app.engine.NativeSeedFinder
import dev.seedseeker.app.model.GpuPreference
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Application-owned GPU state: the user's switch, what the engine says about
 * the GPU, and what the GPU did for the running or last search. Used from the
 * main thread only; every engine call that may block runs on [dispatcher].
 *
 * Nothing here can fail a search or the app. An engine call that throws leaves
 * the last known state in place, and searches carry on with the CPU.
 */
internal class GpuController(
    private val engine: NativeSeedFinder,
    private val preference: GpuPreference,
    private val scope: CoroutineScope,
    private val dispatcher: CoroutineDispatcher = Dispatchers.IO,
) {
    /** The saved choice, whether or not this device has a usable GPU. */
    var enabled by mutableStateOf(preference.isEnabled())
        private set
    var info by mutableStateOf(GpuInfo.UNKNOWN)
        private set

    /** Survives the end of the search, until another starts or its results are cleared or replaced. */
    var status by mutableStateOf(GpuStatus.OFF)
        private set
    var introSeen by mutableStateOf(preference.isIntroSeen())
        private set

    /** Separate from [introSeen], which is stored as the note appears and would hide it at once. */
    var introVisible by mutableStateOf(false)
        private set

    private val commands = Mutex()
    private var infoRequests = 0
    private var sessions = 0
    private var polled: GpuStatus? = null

    /** The user moved the switch. Applies at once, also to a running search. */
    fun choose(on: Boolean) {
        enabled = on
        preference.saveEnabled(on)
        markIntroSeen()
        introVisible = false
        scope.launch {
            // Mutex is fair, so quick changes reach the engine one at a time and in order. A slow
            // probe does not hold it: turning the GPU off is what interrupts one.
            commands.withLock { ask { engine.gpuSetMode(if (on) GpuMode.AUTO else GpuMode.OFF) } }
            refreshInfo()
        }
    }

    /** Asks again after a driver failure. */
    fun retry() {
        // The failure stops being news now, and the line stays empty until the new probe answers.
        if (status.state == GpuState.FAILED) status = GpuStatus.OFF
        info = GpuInfo.UNKNOWN
        scope.launch {
            commands.withLock { ask { engine.gpuRetry() } }
            refreshInfo()
        }
    }

    /** May probe the GPU for seconds the first time; afterwards the engine answers from its cache. */
    fun loadInfo() {
        scope.launch { refreshInfo() }
    }

    private suspend fun refreshInfo() {
        // Answers can overtake each other across a mode change; only the newest question counts.
        val request = ++infoRequests
        val loaded = ask { engine.gpuInfo() } ?: return
        if (request == infoRequests) info = loaded
    }

    /** Throwable, because a library without these entry points fails to link rather than to run. */
    private suspend fun <T : Any> ask(call: () -> T): T? = withContext(dispatcher) {
        try {
            call()
        } catch (_: Throwable) {
            null
        }
    }

    /** A new search starts, or the last one's results are cleared or replaced. */
    fun reset() {
        status = GpuStatus.OFF
        sessions = 0
        introVisible = false
    }

    /** One search opens many native sessions: every checkpoint closes one and resumes in the next. */
    fun sessionOpened() {
        sessions++
        polled = null
    }

    /** The open session's status, read in the search's own poll loop; null when it could not be read. */
    fun observe(next: GpuStatus?) {
        if (next == null) return
        // A reopened session briefly starts over. The search did not, so its status stands.
        if (next.state == GpuState.STARTING && sessions > 1) return
        // Compared with what this session last said, not with what is shown: a session that keeps
        // repeating a failure must not bring it back after Try Again.
        if (next.state == polled?.state && next.reason == polled?.reason) return
        polled = next
        status = next
    }

    /** The GPU has been speeding up a search for long enough to say so, once. */
    fun showIntro() {
        if (introSeen) return
        markIntroSeen()
        introVisible = true
    }

    fun dismissIntro() { introVisible = false }

    private fun markIntroSeen() {
        introSeen = true
        preference.saveIntroSeen()
    }
}
