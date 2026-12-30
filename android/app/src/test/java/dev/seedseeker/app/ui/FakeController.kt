// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import org.json.JSONArray
import org.json.JSONObject

/** The frozen controller contract. No controller tests need a host or live JNI. */
internal class FakeController {
    val calls = mutableListOf<JSONObject>()
    val types get() = calls.map { it.getString("type") }
    var state = "idle"
    var hosting = false
    var origin = ORIGIN
    var suggestedHost = "192.168.0.2"
    var suggestedPort = 46003
    var searching = false
    var waiting = false
    var local = true
    var error: String? = null
    var invite: JSONObject? = null
    var peer: JSONObject? = JSONObject(
        """{"id":"k:🥔","kind":"native","name":"Kitchen","workers":1,"capacity":4,
        "enabled":true,"online":true,"active":1,"tested":5429503678976,"matches":4000000000,
        "rate":322.5,"error":null}"""
    )
    var deferSettings = false
    fun acknowledgeSettings(index: Int) {
        val request = calls.filter { it.getString("type") == "configure" }[index]
        for (key in listOf("name", "workers", "enabled")) peer?.put(key, request.get(key))
    }

    var cancelled = 0
    val session = ControllerSession(onDisconnect = { cancelled++ }, command = ::command)

    fun command(bytes: ByteArray): ByteArray {
        val request = JSONObject(bytes.decodeToString())
        calls += request
        when (request.getString("type")) {
            "suggestHost" -> return JSONObject()
                .put("host", suggestedHost).put("port", suggestedPort).toString().encodeToByteArray()
            "controller", "invite", "revoke" -> Unit // Simulate the asynchronous host response in the test.
            "control" -> {
                state = "connecting"
                hosting = false
                origin = ORIGIN
            }
            "host" -> {
                state = "online"
                hosting = true
                origin = "http://${request.getString("host")}:${request.getInt("port")}"
            }
            "disconnect" -> {
                state = "idle"
                hosting = false
                invite = null
            }
            "local" -> local = request.getBoolean("enabled")
            "configure" -> if (!deferSettings) acknowledgeSettings(types.count { it == "configure" } - 1)
            "forget" -> peer = null
            else -> error("Unexpected command")
        }
        return JSONObject().put("state", state)
            .put("hosting", hosting)
            .put("origin", if (state == "idle") JSONObject.NULL else origin)
            .put("error", error ?: JSONObject.NULL)
            .put("local", local).put("searching", searching).put("waiting", waiting)
            .put("tested", 5429503679476L).put("matches", 4000000001L).put("rate", 442.75)
            .put("localTested", 500).put("localMatches", 1).put("localRate", 120.25)
            .put("peers", JSONArray().apply { if (state == "online") peer?.let { put(it) } })
            .put("invite", invite ?: JSONObject.NULL).toString().encodeToByteArray()
    }

    fun issue(expiresAt: Long = System.currentTimeMillis() + 300_000) {
        invite = JSONObject().put("link", INVITE).put("expiresAt", expiresAt)
    }

    companion object {
        const val ORIGIN = "http://192.168.0.2:46003"
        const val HOST = "$ORIGIN/#host=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
        const val INVITE = "$ORIGIN/join#join=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    }
}
