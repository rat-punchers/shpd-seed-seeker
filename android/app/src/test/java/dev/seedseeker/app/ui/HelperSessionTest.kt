// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import dev.seedseeker.app.engine.JniBindings
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

private const val ADDRESS = "192.168.0.4:46003"

@OptIn(ExperimentalCoroutinesApi::class)
class HelperSessionTest {
    private val calls = mutableListOf<JSONObject>()
    private var response = snapshot("connecting")
    private var discoveryResponse = """{"hosts":[]}""".encodeToByteArray()

    private fun session(
        cores: Int = 8,
        ioDispatcher: CoroutineDispatcher = kotlinx.coroutines.Dispatchers.Unconfined,
    ) = HelperSession(cores, ioDispatcher = ioDispatcher, initialName = "Android") { request ->
        val json = JSONObject(request.decodeToString())
        calls += json
        if (json.getString("type") == "discover") discoveryResponse else response
    }

    private fun snapshot(state: String, error: String? = null) = JSONObject()
        .put("state", state).put("name", "Renamed").put("workers", 2).put("capacity", 3)
        .put("active", 1).put("tested", 5_429_503_678_976L).put("matches", 4_000_000_000L)
        .put("rate", 250.5).put("error", error ?: JSONObject.NULL).toString().encodeToByteArray()

    private fun commands() = calls.map { it.getString("type") }

    @Test fun joinValidatesAddressTrimmedUtf16NameAndCapsWorkers() {
        assertEquals(1, session(0).ceiling)
        assertEquals(64, session(64).ceiling)
        assertEquals(1024, session(2000).ceiling)
        val helper = session(3)
        assertEquals(1, helper.capacity)
        assertEquals(3, helper.ceiling)
        assertFalse(helper.canJoin)
        for (invalidAddr in listOf("", "   ", "192.168.0.4\n:46003")) {
            helper.address = invalidAddr
            assertFalse(helper.canJoin)
            helper.join()
        }
        helper.address = "  $ADDRESS  "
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
        assertEquals(setOf("type", "address", "name", "capacity"), calls.single().keys().asSequence().toSet())
        assertEquals(ADDRESS, calls.single().getString("address"))
        assertEquals(valid, calls.single().getString("name"))
        assertEquals(3, calls.single().getInt("capacity"))
        assertEquals(ADDRESS, helper.origin)
        assertFalse(helper.canJoin)
        helper.stop()
        assertNull(helper.origin)
        assertTrue(helper.canJoin)
        assertEquals(listOf("join", "leave"), commands())
    }

    @Test fun refreshDiscoveryRunsOnIoDispatcherAndPopulatesHosts() = runTest {
        val ioDispatcher = StandardTestDispatcher(testScheduler)
        discoveryResponse = """{"hosts":[
            {"name":"Desk","origin":"http://192.168.1.20:46003","source":"lan","peers":2,"compatible":true},
            {"name":"Old","origin":"http://100.64.0.5:46003","source":"tailnet","peers":0,"compatible":false}
        ]}""".encodeToByteArray()
        val helper = session(ioDispatcher = ioDispatcher)
        helper.refreshDiscovery()
        assertFalse(helper.discovering)
        assertEquals(listOf("discover"), commands())
        assertEquals(2, helper.discovered.size)
        val lan = helper.discovered[0]
        val incompatible = helper.discovered[1]
        assertTrue(helper.canJoinHost(lan))
        assertFalse(helper.canJoinHost(incompatible))

        helper.join(lan.origin)
        assertEquals(listOf("discover", "join"), commands())
        assertEquals(lan.origin, calls.last().getString("address"))
        assertEquals(lan.origin, helper.address)
    }

    @Test fun reportsControllerChangesUntilTerminalErrorAndAllowsRejoining() {
        val helper = session()
        helper.address = ADDRESS
        helper.join()
        for (state in listOf("ready", "searching", "disabled", "reconnecting")) {
            response = snapshot(state)
            helper.poll()
            assertEquals(
                HelperStatus(
                    HelperState.valueOf(state.uppercase()), "Renamed", 2, 3, 1,
                    5_429_503_678_976L, 4_000_000_000L, 250.5,
                ),
                helper.status,
            )
            assertFalse(helper.canJoin)
        }
        response = snapshot("error", "Controller disconnected.")
        helper.poll()
        assertEquals("Controller disconnected.", helper.status.error)
        assertNull(helper.origin)
        assertTrue(helper.canJoin)
        helper.poll()
        assertEquals("leave", commands().last())
    }

    @Test fun stalePanelCallbacksCannotJoinOrStopANewSession() {
        val first = session()
        first.address = ADDRESS
        first.join()
        first.close()
        val next = session()
        next.address = ADDRESS
        next.join()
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
        helper.address = ADDRESS
        response = byteArrayOf()
        helper.join()
        assertEquals(HelperState.ERROR, helper.status.state)
        assertEquals("Could not read helper status. Try rejoining.", helper.status.error)
        assertEquals(listOf("join", "leave"), commands())
    }

    private fun failFirstLeave() = HelperSession(4, initialName = "Android") { request ->
        calls += JSONObject(request.decodeToString())
        if (calls.size == 2) error("Temporary failure")
        snapshot("ready")
    }

    @Test fun failedStopKeepsControlsAvailableAndRetriesBeforePolling() {
        val helper = failFirstLeave()
        helper.address = ADDRESS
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
        helper.address = ADDRESS
        helper.join()
        helper.close()
        assertEquals(listOf("join", "leave", "leave"), commands())
        helper.close()
        helper.poll()
        assertEquals(3, calls.size)
        assertFalse(helper.status.helping)
    }

    @Test fun nativeBridgeRejectsPublicHttpAddressWithoutOpeningAConnection() {
        val helper = HelperSession()
        helper.address = "http://8.8.8.8:46003"
        helper.join()
        assertEquals(HelperState.ERROR, helper.status.state)
        assertFalse(helper.status.error.isNullOrBlank())
        assertEquals(HelperStatus(), HelperStatus.decode(JniBindings.cluster("""{"type":"status"}""".encodeToByteArray())))
    }

    @Test fun directJoinValidatesCloudLinkKeepsTokenOutOfAddressAndClearDraftResetsError() {
        val helper = session(4)
        helper.join("http://evil.example/join#join=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "Phone", 2)
        assertEquals(HelperState.ERROR, helper.status.state)
        assertTrue(calls.isEmpty())
        assertEquals("", helper.address)

        helper.address = "https://seedseeker.nerdcoder.xyz/join?room=ABCDEFGHIJKLMNOPQRSTUVWX#join=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        helper.clearDraft()
        assertEquals(HelperState.IDLE, helper.status.state)
        assertEquals("", helper.address)
        assertNull(helper.origin)

        val link = "https://seedseeker.nerdcoder.xyz/join?room=ABCDEFGHIJKLMNOPQRSTUVWX#join=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        helper.join(link, "Phone", 2)
        assertTrue(helper.status.helping)
        assertEquals("https://seedseeker.nerdcoder.xyz", helper.origin)
        assertEquals("", helper.address)
        assertEquals(link, calls.single().getString("address"))
    }

    @Test fun joinStartsForegroundServiceOnlyOnSuccessAndHandlesServiceFailures() {
        var starts = 0
        var failStart: Exception? = null
        val helper = HelperSession(
            4,
            ioDispatcher = kotlinx.coroutines.Dispatchers.Unconfined,
            initialName = "Android",
            startService = {
                starts++
                failStart?.let { throw it }
            },
        ) { request ->
            calls += JSONObject(request.decodeToString())
            response
        }

        response = snapshot("error", "Rejected")
        helper.address = ADDRESS
        helper.join()
        assertEquals(0, starts)
        assertFalse(helper.helpingFlow.value)

        response = snapshot("connecting")
        helper.join()
        assertEquals(1, starts)
        assertTrue(helper.helpingFlow.value)

        helper.interrupt("Stopped by system.")
        assertFalse(helper.status.helping)
        assertFalse(helper.helpingFlow.value)
        assertEquals(HelperState.ERROR, helper.status.state)
        assertEquals("Stopped by system.", helper.status.error)
        assertEquals("leave", commands().last())

        failStart = IllegalStateException("blocked")
        helper.join()
        assertEquals(2, starts)
        assertFalse(helper.status.helping)
        assertFalse(helper.helpingFlow.value)
        assertEquals(HelperState.ERROR, helper.status.state)
        assertTrue(helper.status.error.orEmpty().contains("blocked"))
        assertEquals("leave", commands().last())
    }
}
