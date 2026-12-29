// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import dev.seedseeker.app.ui.FakeController.Companion.HOST
import dev.seedseeker.app.ui.FakeController.Companion.INVITE
import dev.seedseeker.app.ui.FakeController.Companion.ORIGIN
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class ControllerSessionTest {
    private val fake = FakeController()
    private val controller = fake.session
    private val draft = HostLink()

    @Test fun pastePreviewsOnlyASafeHostAndReplacesThePreviousCredential() {
        for (bad in listOf(null, "", "bad", INVITE, "https://host/#host=", "file:///host/#host=secret",
            "https://user:secret@host/#host=secret", "http://host/?key=secret#host=secret", "//host/#host=secret",
            "http://host/path#host=secret", "https://host/#host=" + "a".repeat(4096))) {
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
        controller.invite()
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

    @Test fun asynchronousInvitesCannotBeCopiedWhileRevokingOrAfterExpiry() {
        var now = 0L
        val session = ControllerSession(now = { now }, command = fake::command)
        fake.state = "online"
        session.poll()
        session.invite()
        session.invite()
        assertTrue(session.invitationPending)
        assertNull(session.invitationToCopy())
        fake.issue(300_000)
        session.poll()
        assertEquals(INVITE, session.invitationToCopy())
        assertFalse(session.status.toString().contains("#join="))
        session.revoke()
        session.revoke()
        session.poll()
        assertTrue(session.invitationPending)
        assertNull(session.invitationToCopy())
        fake.invite = null
        session.poll()
        assertFalse(session.invitationPending)
        assertEquals(1, fake.types.count { it == "invite" })
        assertEquals(1, fake.types.count { it == "revoke" })
        fake.issue(300_000)
        session.poll()
        now = 300_000
        assertNull(session.invitationToCopy())
        session.poll()
        assertNull(session.status.invite)
    }

    @Test fun reconnectingKeepsTheRunAndTerminalFailureStopsItOnce() {
        fake.state = "online"
        fake.issue()
        controller.poll()
        fake.state = "reconnecting"
        controller.poll()
        assertTrue(controller.status.active)
        assertNull(controller.invitationToCopy())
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
}
