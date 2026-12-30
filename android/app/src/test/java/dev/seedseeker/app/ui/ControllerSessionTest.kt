// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import dev.seedseeker.app.ui.FakeController.Companion.HOST
import dev.seedseeker.app.ui.FakeController.Companion.ORIGIN
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class ControllerSessionTest {
    private val fake = FakeController()
    private val controller = fake.session
    private val draft = HostLink()

    @Test fun pastePreviewsOnlyASafeHostAndReplacesThePreviousCredential() {
        for (bad in listOf(
            null, "", "bad", "$ORIGIN/join#join=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "https://host/#host=", "file:///host/#host=secret",
            "https://user:secret@host/#host=secret", "http://host/?key=secret#host=secret",
            "//host/#host=secret", "http://host/path#host=secret",
            "https://host/#host=" + "a".repeat(4096),
        )) {
            draft.paste(HOST)
            assertEquals(ORIGIN, draft.origin)
            draft.paste(bad)
            assertTrue(draft.invalid)
            assertNull(draft.origin)
            controller.connect(draft)
        }
        assertTrue(fake.calls.isEmpty())
        draft.paste("   $HOST\n")
        assertFalse(draft.invalid)
        assertFalse(draft.toString().contains("#host"))
        controller.connect(draft)
        assertNull(draft.origin)
        assertEquals(HOST, fake.calls.single().getString("link"))
        assertEquals(ControllerState.CONNECTING, controller.status.state)
        draft.paste(HOST)
        controller.connect(draft)
        controller.disconnect()
        controller.disconnect()
        assertEquals(listOf("control", "disconnect"), fake.types)
        assertEquals(1, fake.cancelled)
        assertEquals(ControllerStatus(), controller.status)
    }

    @Test fun controlReportsLiveMetricsAndConfiguresTheOfflinePeerByOpaqueId() {
        fake.state = "online"
        fake.searching = true
        fake.waiting = true
        fake.peer!!.put("online", false).put("error", "Lost connection")
        controller.poll()
        assertTrue(controller.status.searching)
        assertTrue(controller.status.waiting)
        assertEquals("Waiting for workers", controller.status.summary)
        assertEquals(ScanMetrics(5429503679476L, 4000000001L, 442.75), controller.status.total)
        assertEquals(ScanMetrics(500, 1, 120.25), controller.status.device)
        val peer = controller.status.peers.single()
        assertEquals(ScanMetrics(5429503678976L, 4000000000L, 322.5), peer.metrics)
        assertEquals("Lost connection", peer.error)
        controller.setLocal(false)
        assertFalse(controller.status.local)
        for (bad in listOf("", "a\nb", "🌍".repeat(21))) controller.configure(peer.id, bad, 1, true)
        for (bad in listOf(0, 5)) controller.configure(peer.id, "Name", bad, false)
        controller.configure(peer.id, "  Home 🎲  ", 4, false)
        val command = fake.calls.last()
        assertEquals("Home 🎲", command.getString("name"))
        assertEquals(4, command.getInt("workers"))
        assertFalse(command.getBoolean("enabled"))
        assertEquals(peer.id, command.getString("id"))
        controller.forget(peer.id)
        assertEquals(peer.id, fake.calls.last().getString("id"))
        controller.configure(peer.id, "Stale", 1, true)
        controller.forget(peer.id)
        assertEquals(listOf("controller", "local", "configure", "forget"), fake.types)
    }

    @Test fun checkpointsAccumulateFinalCountsByIdButUseOnlyTheLiveRate() {
        fake.state = "online"
        controller.poll()
        controller.sessionOpened(null)
        val total = controller.status.total
        val device = controller.status.device
        fake.peer!!.put("tested", 50).put("matches", 5)
        val saved = controller.checkpoint()
        fake.peer!!.put("tested", 25).put("matches", 3).put("rate", 321.5)
        controller.sessionOpened(saved)
        controller.poll()
        assertEquals(total.including(total), controller.status.total)
        assertEquals(device.including(device), controller.status.device)
        assertEquals(ScanMetrics(75, 8, 321.5), controller.status.peers.single().metrics)
        fake.peer!!.put("id", "new-helper")
        controller.poll()
        assertEquals(25, controller.status.peers.single().metrics.tested)
        controller.sessionOpened(null)
        assertEquals(total, controller.status.total)
    }

    @Test fun reconnectingKeepsTheRunAndTerminalFailureStopsItOnce() {
        fake.state = "online"
        controller.poll()
        fake.state = "reconnecting"
        controller.poll()
        assertTrue(controller.status.active)
        assertEquals(0, fake.cancelled)
        fake.state = "error"
        fake.error = "Check $HOST"
        controller.poll()
        assertFalse(controller.status.active)
        assertFalse(controller.status.error.orEmpty().contains("#host="))
        assertEquals(1, fake.cancelled)
        controller.disconnect()
        assertEquals(1, fake.cancelled)
    }

    @Test fun invalidResponseCleansUpANativeControllerAndRetriesFailedDisconnect() {
        val calls = mutableListOf<String>()
        val session = ControllerSession { bytes ->
            calls += JSONObject(bytes.decodeToString()).getString("type")
            if (calls.size == 2) error("Temporary JNI failure")
            byteArrayOf()
        }
        draft.paste(HOST)
        session.connect(draft)
        assertEquals(ControllerState.ERROR, session.status.state)
        assertEquals(listOf("control", "disconnect", "disconnect"), calls)
    }

    @Test fun pollPreservesDecodeErrorUntilDisconnectClearsNativeState() {
        var failDecode = false
        val session = ControllerSession(command = { bytes ->
            val type = JSONObject(bytes.decodeToString()).getString("type")
            if (failDecode && type == "controller") byteArrayOf() else fake.command(bytes)
        })
        fake.state = "online"
        session.poll()
        assertTrue(session.status.online)
        failDecode = true
        session.poll()
        assertEquals(ControllerState.ERROR, session.status.state)
        assertEquals("Could not read controller status. Reconnect to try again.", session.status.error)
        failDecode = false
        session.poll()
        assertEquals(ControllerState.ERROR, session.status.state)
        session.disconnect()
        assertEquals(ControllerState.IDLE, session.status.state)
        assertEquals("disconnect", fake.types.last())
    }

    @Test fun pendingSettingsExpireAfterTenSecondsAndRefreshOnNewEdit() {
        var now = 1_000L
        val session = ControllerSession(now = { now }, command = fake::command)
        fake.state = "online"
        fake.deferSettings = true
        session.poll()
        val peer = session.status.peers.single()
        session.configure(peer.id, "Desk", 3, false)
        assertTrue(session.status.peers.single().updating)
        assertEquals("Desk", session.status.peers.single().name)
        now = 7_000L
        session.poll()
        assertTrue(session.status.peers.single().updating)
        session.configure(peer.id, "Office", 2, false)
        now = 16_999L
        session.poll()
        assertTrue(session.status.peers.single().updating)
        assertEquals("Office", session.status.peers.single().name)
        now = 17_000L
        session.poll()
        val reverted = session.status.peers.single()
        assertFalse(reverted.updating)
        assertEquals("Kitchen", reverted.name)
        assertEquals(1, reverted.workers)
        assertTrue(reverted.enabled)
    }

    @Test fun decodeReadsControllerStatusWithoutInviteAndUpdatesSummary() {
        val base = """{"state":"online","origin":"http://192.168.1.20:46003","error":null,
            "local":true,"searching":false,"waiting":false,
            "tested":0,"matches":0,"rate":0.0,"localTested":0,"localMatches":0,"localRate":0.0,
            "peers":[]}"""
        val omitted = ControllerStatus.decode(base.encodeToByteArray())
        assertFalse(omitted.hosting)
        assertEquals("Connected", omitted.summary)

        val hostingJson = JSONObject(base).put("hosting", true).toString().encodeToByteArray()
        val hosting = ControllerStatus.decode(hostingJson)
        assertTrue(hosting.hosting)
        assertEquals("Hosting cluster", hosting.summary)
        assertEquals("Distributed search", hosting.copy(searching = true).summary)
        assertEquals("Connecting…", omitted.copy(state = ControllerState.CONNECTING).summary)
        assertEquals("Starting host…", hosting.copy(state = ControllerState.CONNECTING).summary)
    }

    @Test fun hostDraftDefaultsToAllInterfacesAllowsBlankAndValidatesPort() {
        val draft = HostDraft()
        assertEquals("0.0.0.0", draft.host)
        assertEquals(46003, draft.port)
        assertTrue(draft.canHost)
        draft.host = "   "
        assertTrue(draft.validHost)
        assertTrue(draft.canHost)
        draft.host = "bad\nhost"
        assertFalse(draft.validHost)
        assertFalse(draft.canHost)
        draft.host = "0.0.0.0"
        for (bad in listOf("", " ", "0", "65536", "-1", "+46003", "٤٦٠٠٣", "４６００３", "46003a")) {
            draft.portText = bad
            assertNull("port '$bad' should be rejected", draft.port)
            assertFalse(draft.validPort)
            assertFalse(draft.canHost)
        }
        draft.portText = " 46009 "
        assertEquals(46009, draft.port)
        assertTrue(draft.canHost)
    }

    @Test fun hostDefaultsBlankToAllInterfacesSendsNameAndCleansUpOnDecodeFailure() {
        for (badPort in listOf(-1, 0, 65536)) controller.host("0.0.0.0", badPort)
        controller.host("bad\nhost", 46003)
        assertTrue(fake.calls.isEmpty())

        controller.host("   ", 46003)
        val sent = fake.calls.single()
        assertEquals(setOf("type", "host", "port", "name"), sent.keys().asSequence().toSet())
        assertEquals("host", sent.getString("type"))
        assertEquals("0.0.0.0", sent.getString("host"))
        assertEquals(46003, sent.getInt("port"))
        assertEquals("Pixel", sent.getString("name"))
        assertTrue(controller.status.hosting)
        assertTrue(controller.status.online)
        assertEquals("http://192.168.1.20:46003", controller.status.origin)
        assertEquals("Hosting cluster", controller.status.summary)

        // Ignored while already active.
        controller.host("10.0.0.5", 46004)
        assertEquals(1, fake.calls.size)

        val calls = mutableListOf<String>()
        val failing = ControllerSession { bytes ->
            calls += JSONObject(bytes.decodeToString()).getString("type")
            if (calls.size == 2) error("Temporary JNI failure")
            byteArrayOf()
        }
        failing.host("192.168.1.20", 46003)
        assertEquals(ControllerState.ERROR, failing.status.state)
        assertEquals(listOf("host", "disconnect", "disconnect"), calls)
    }

    @Test fun parseDiscoveredHostsParsesValidHostsAndSkipsInvalidEntries() {
        val json = """{
            "hosts": [
                {"name":"Desk","origin":"http://192.168.1.20:46003","source":"lan","peers":2,"compatible":true},
                {"name":"  ","origin":"http://100.64.0.9:46003","source":"Tailnet","peers":-1,"compatible":false},
                {"name":"Bad","origin":"javascript:alert(1)","source":"lan","peers":0,"compatible":true},
                {"name":"Bad2","origin":"http://user:pass@192.168.1.20:46003","source":"lan","peers":0,"compatible":true}
            ]
        }"""
        val hosts = parseDiscoveredHosts(json)
        assertEquals(
            listOf(
                DiscoveredHost("Desk", "http://192.168.1.20:46003", "lan", 2, true),
                DiscoveredHost("http://100.64.0.9:46003", "http://100.64.0.9:46003", "tailnet", 0, false),
            ),
            hosts,
        )
        assertEquals(emptyList<DiscoveredHost>(), parseDiscoveredHosts("not json"))
        assertEquals(emptyList<DiscoveredHost>(), parseDiscoveredHosts("{}"))
    }
}
