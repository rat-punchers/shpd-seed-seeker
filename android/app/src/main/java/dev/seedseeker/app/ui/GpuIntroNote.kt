// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import dev.seedseeker.app.engine.GpuState
import kotlinx.coroutines.delay

/** How long the GPU must have been speeding up a search before the app says so. */
internal const val GPU_INTRO_DELAY_MILLIS = 2_000L

/**
 * The first-use note: a snackbar on the Finder, the first time a search is
 * really sped up. Leaving the Finder, the app, or the `active` state restarts
 * the wait, and takes a note already on screen down until they are back.
 */
@Composable
internal fun GpuIntroNote(
    gpu: GpuController,
    searching: Boolean,
    onFinder: Boolean,
    snackbarHostState: SnackbarHostState,
    onSettings: () -> Unit,
) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val openSettings by rememberUpdatedState(onSettings)
    val spedUp = gpu.status.state == GpuState.ACTIVE && onFinder

    val waiting = spedUp && searching && !gpu.introSeen
    LaunchedEffect(gpu, lifecycle, waiting) {
        if (waiting) lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            delay(GPU_INTRO_DELAY_MILLIS)
            gpu.showIntro()
        }
    }

    // Not tied to the search still running: a fast one would take the note away unread.
    val showing = spedUp && gpu.introVisible
    LaunchedEffect(gpu, lifecycle, showing) {
        if (showing) lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            val result = snackbarHostState.showSnackbar(
                GPU_INTRO_MESSAGE, GPU_INTRO_ACTION, withDismissAction = true,
                // With an action the default would never time out, and hold back every later notice.
                duration = SnackbarDuration.Long,
            )
            gpu.dismissIntro()
            if (result == SnackbarResult.ActionPerformed) openSettings()
        }
    }
}
