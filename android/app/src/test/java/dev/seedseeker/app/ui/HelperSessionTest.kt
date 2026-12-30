// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import dev.seedseeker.app.engine.JniBindings
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

private const val LINK = "http://192.168.0.4:46003/join#join=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"

class HelperSessionTest {
    private val calls = mutableListOf<JSONObject>()
    private var response = snapshot("connecting")

    private fun session(cores: Int = 8) = HelperSession(cores) { request ->
        calls += JSONObject(request.decodeToString())
        response
    }

    private fun snapshot(state: String, error: String? = null) = JSONObject()
        .put("state", state).put("name", "Renamed").put("workers", 2).put("capacity", 3)
        .put("active", 1).put("tested", 5_429_503_678_976L).put("matches", 4_000_000_000L)
        .put("rate", 250.5).put("error", error ?: JSONObject.NULL).toString().encodeToByteArray()

    private fun commands() = calls.map { it.getString("type") }

    @Test fun joinValidatesTrimmedUtf16NameAndCapsWorkersWithoutChangingLocalSearchSettings() {
        assertEquals(1, session(0).ceiling)
        assertEquals(64, session(64).ceiling)
        assertEquals(1024, session(2000).ceiling)
        val helper = session(3)
        assertEquals(1, helper.capacity)
        assertEquals(3, helper.ceiling)
        assertFalse(helper.canJoin)
        helper.paste("  $LINK\n")
        assertEquals("http://192.168.0.4:46003", helper.origin)
        val valid = "🎲".repeat(19) + "é\""
        for (invalid in listOf("  ", valid + "a", "A\nB")) {
            helper.name = invalid
            assertFalse(helper.canJoin)
            helper.join()
        }
        helper.name = " $valid "
        for (invalid in listOf(0, 4)) {
            helper.capacity = invalid
            assertFalse(helper.canJoin)
            helper.join()
        }
        helper.capacity = 3
        assertTrue(helper.canJoin)
        helper.join()
        helper.join()
        assertEquals(listOf("join"), commands())
        assertEquals(LINK, calls.single().getString("link"))
        assertEquals(valid, calls.single().getString("name"))
        assertEquals(3, calls.single().getInt("capacity"))
        assertFalse(helper.canJoin)
        helper.stop()
        assertNull(helper.origin)
        helper.join()
        assertEquals(listOf("join", "leave"), commands())
    }

    @Test fun badClipboardReplacesAnyInvitationWithoutExposingItsContents() {
        val helper = session()
        for (bad in listOf(null, "", "bad text", "//host/join#join=secret", "http://user@host/join#join=secret",
            "https://host/join#join=", "https://host/#host=secret", "file:///join#join=secret")) {
            helper.paste(LINK)
            assertTrue(helper.canJoin)
            helper.paste(bad)
            assertNull(helper.origin)
            assertFalse(helper.canJoin)
            assertFalse(helper.status.error.orEmpty().contains("secret"))
            helper.join()
        }
        assertTrue(calls.isEmpty())
    }

    @Test fun reportsControllerChangesUntilTerminalErrorAndAllowsFreshPairing() {
        val helper = session()
        helper.paste(LINK)
        helper.join()
        for (state in listOf("ready", "searching", "disabled", "reconnecting")) {
            response = snapshot(state)
            helper.poll()
            assertEquals(HelperStatus(HelperState.valueOf(state.uppercase()), "Renamed", 2, 3, 1,
                5_429_503_678_976L, 4_000_000_000L, 250.5), helper.status)
            assertFalse(helper.canJoin)
        }
        response = snapshot("error", "Link expired.")
        helper.poll()
        assertEquals("Link expired.", helper.status.error)
        assertFalse(helper.canJoin)
        assertNull(helper.origin)
        helper.poll()
        assertEquals("leave", commands().last())
        helper.paste(LINK)
        assertTrue(helper.canJoin)
    }

    @Test fun stalePanelCallbacksCannotJoinOrStopANewSession() {
        val first = session()
        first.paste(LINK)
        first.join()
        first.close()
        val next = session()
        next.paste(LINK)
        next.join()
        first.paste(LINK)
        first.join()
        first.poll()
        first.stop()
        first.close()
        next.poll()
        next.stop()
        next.close()
        assertEquals(listOf("join", "leave", "join", "status", "leave"), commands())
    }

    @Test fun unreadableJoinResponseStillCancelsTheNativeHelper() {
        val helper = session()
        helper.paste(LINK)
        response = byteArrayOf()
        helper.join()
        assertEquals(HelperState.ERROR, helper.status.state)
        assertEquals(listOf("join", "leave"), commands())
    }

    private fun failFirstLeave() = HelperSession(4) { request ->
        calls += JSONObject(request.decodeToString())
        if (calls.size == 2) error("Temporary failure")
        snapshot("ready")
    }

    @Test fun failedStopKeepsControlsAvailableAndRetriesBeforePolling() {
        val helper = failFirstLeave()
        helper.paste(LINK)
        helper.join()
        helper.stop()
        assertTrue(helper.status.helping)
        assertNotNull(helper.status.error)
        helper.poll()
        assertEquals(listOf("join", "leave", "leave"), commands())
        assertFalse(helper.status.helping)
    }

    @Test fun closingRetriesAFailedLeaveBeforeDisposal() {
        val helper = failFirstLeave()
        helper.paste(LINK)
        helper.join()
        helper.close()
        assertEquals(listOf("join", "leave", "leave"), commands())
        helper.close()
        helper.poll()
        assertEquals(3, calls.size)
        assertFalse(helper.status.helping)
    }

    @Test fun nativeBridgeRejectsAnInvalidTokenWithoutOpeningAConnection() {
        val helper = HelperSession()
        helper.paste("http://127.0.0.1/join#join=invalid")
        helper.join()
        assertEquals(HelperState.ERROR, helper.status.state)
        assertFalse(helper.status.error.isNullOrBlank())
        assertFalse(helper.status.error.orEmpty().contains("#join="))
        assertEquals(HelperStatus(), HelperStatus.decode(JniBindings.cluster("""{"type":"status"}""".encodeToByteArray())))
    }
}
