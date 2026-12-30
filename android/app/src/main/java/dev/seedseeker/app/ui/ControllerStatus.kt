// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import java.net.URI
import org.json.JSONObject

internal enum class ControllerState { IDLE, CONNECTING, ONLINE, RECONNECTING, ERROR }

internal data class ScanMetrics(val tested: Long = 0, val matches: Long = 0, val rate: Double = 0.0) {
    fun including(previous: ScanMetrics?) = if (previous == null) this else copy(
        tested = tested + previous.tested, matches = matches + previous.matches,
    )
}

/** A Finder run spans multiple native sessions. Carry only counts across a checkpoint. */
internal class ClusterCounts(status: ControllerStatus) {
    private val total = status.total
    private val device = status.device
    private val helpers = status.peers.associate { it.id to it.metrics }

    fun addTo(next: ControllerStatus) = next.copy(
        total = next.total.including(total),
        device = next.device.including(device),
        peers = next.peers.map { peer -> peer.copy(metrics = peer.metrics.including(helpers[peer.id])) },
    )
}

internal data class ClusterPeer(
    val id: String,
    val kind: String,
    val name: String,
    val workers: Int,
    val capacity: Int,
    val enabled: Boolean,
    val online: Boolean,
    val active: Int,
    val metrics: ScanMetrics,
    val error: String?,
    val updating: Boolean = false,
)

internal data class DiscoveredHost(
    val name: String,
    val origin: String,
    val source: String,
    val peers: Int,
    val compatible: Boolean,
)

internal data class ControllerStatus(
    val state: ControllerState = ControllerState.IDLE,
    val hosting: Boolean = false,
    val origin: String? = null,
    val error: String? = null,
    val local: Boolean = true,
    val searching: Boolean = false,
    val waiting: Boolean = false,
    val total: ScanMetrics = ScanMetrics(),
    val device: ScanMetrics = ScanMetrics(),
    val peers: List<ClusterPeer> = emptyList(),
) {
    val active get() = state != ControllerState.IDLE && state != ControllerState.ERROR
    val online get() = state == ControllerState.ONLINE

    companion object {
        fun decode(bytes: ByteArray): ControllerStatus = with(JSONObject(bytes.decodeToString())) {
            val origin = (opt("origin") as? String)?.let { clusterOrigin(it) }
            val peers = getJSONArray("peers")
            ControllerStatus(
                state = ControllerState.valueOf(getString("state").uppercase()),
                hosting = optBoolean("hosting", false),
                origin = origin,
                error = clusterError(),
                local = getBoolean("local"),
                searching = getBoolean("searching"),
                waiting = getBoolean("waiting"),
                total = metrics(),
                device = ScanMetrics(getLong("localTested"), getLong("localMatches"), getDouble("localRate")),
                peers = List(peers.length()) { index ->
                    with(peers.getJSONObject(index)) {
                        ClusterPeer(
                            id = getString("id"), kind = getString("kind"), name = getString("name"),
                            workers = getInt("workers"), capacity = getInt("capacity"),
                            enabled = getBoolean("enabled"), online = getBoolean("online"),
                            active = getInt("active"), metrics = metrics(), error = clusterError(),
                        )
                    }
                },
            )
        }

        private fun JSONObject.metrics() = ScanMetrics(getLong("tested"), getLong("matches"), getDouble("rate"))
    }
}

internal fun parseDiscoveredHosts(json: String): List<DiscoveredHost> = runCatching {
    val hosts = JSONObject(json).optJSONArray("hosts") ?: return emptyList()
    buildList(hosts.length()) {
        for (index in 0 until hosts.length()) {
            val item = hosts.optJSONObject(index) ?: continue
            val origin = (item.opt("origin") as? String)?.let { clusterOrigin(it) } ?: continue
            val name = (item.opt("name") as? String)?.trim()?.takeIf { it.isNotEmpty() } ?: origin
            val source = (item.opt("source") as? String)?.trim()?.lowercase().orEmpty()
            val peers = (item.opt("peers") as? Number)?.toInt()?.coerceAtLeast(0) ?: 0
            val compatible = item.optBoolean("compatible", true)
            add(DiscoveredHost(name = name, origin = origin, source = source, peers = peers, compatible = compatible))
        }
    }
}.getOrDefault(emptyList())

internal fun JSONObject.clusterError() = (opt("error") as? String)?.let {
    if ("#host=" in it) "Check the private link and try again." else it
}

internal fun validDeviceName(value: String) = value.trim().let { it.length in 1..40 && it.none(Char::isISOControl) }

/** Only render a parsed HTTP(S) origin. Rust owns token validation and the network policy. */
internal fun clusterOrigin(text: String, role: String? = null): String? {
    val uri = runCatching { if (text.length <= 4096) URI(text) else null }.getOrNull() ?: return null
    if (uri.host == null || uri.scheme?.lowercase() !in setOf("http", "https") ||
        uri.rawUserInfo != null || uri.rawQuery != null || uri.port > 65535
    ) return null
    if (role == null) {
        if (uri.rawPath !in setOf("", "/") || uri.rawFragment != null) return null
    } else {
        if (role != "host") return null
        val fragment = uri.rawFragment ?: return null
        if (uri.rawPath != "/" || !fragment.startsWith("host=") || fragment.length <= 5) return null
    }
    return "${uri.scheme}://${uri.rawAuthority}"
}
