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
    var searching = false
    var waiting = false
    var total = ScanMetrics(5_429_503_679_476L, 4_000_000_001L, 442.75)
    var device = ScanMetrics(500, 1, 120.25)
    var local = true
    var error: String? = null
    var discoveredHosts = JSONArray()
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
    val session = ControllerSession(onDisconnect = { cancelled++ }, deviceName = { "Pixel" }, command = ::command)

    fun command(bytes: ByteArray): ByteArray {
        val request = JSONObject(bytes.decodeToString())
        calls += request
        when (request.getString("type")) {
            "discover" -> return JSONObject().put("hosts", discoveredHosts).toString().encodeToByteArray()
            "controller" -> Unit
            "control" -> {
                state = "connecting"
                hosting = false
                origin = ORIGIN
            }
            "host" -> {
                state = "online"
                hosting = true
                val requestedHost = (request.opt("host") as? String)?.trim().orEmpty()
                val advertiseHost = if (requestedHost.isEmpty() || requestedHost == "0.0.0.0") "192.168.1.20" else requestedHost
                origin = "http://$advertiseHost:${request.getInt("port")}"
            }
            "disconnect" -> {
                state = "idle"
                hosting = false
            }
            "local" -> local = request.getBoolean("enabled")
            "configure" -> if (!deferSettings) acknowledgeSettings(types.count { it == "configure" } - 1)
            "forget" -> peer = null
            else -> error("Unexpected command: ${request.getString("type")}")
        }
        return JSONObject().put("state", state)
            .put("hosting", hosting)
            .put("origin", if (state == "idle") JSONObject.NULL else origin)
            .put("error", error ?: JSONObject.NULL)
            .put("local", local).put("searching", searching).put("waiting", waiting)
            .put("tested", total.tested).put("matches", total.matches).put("rate", total.rate)
            .put("localTested", device.tested).put("localMatches", device.matches).put("localRate", device.rate)
            .put("peers", JSONArray().apply { if (state == "online") peer?.let { put(it) } })
            .toString().encodeToByteArray()
    }

    companion object {
        const val ORIGIN = "http://192.168.0.2:46003"
        const val HOST = "$ORIGIN/#host=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
    }
}
