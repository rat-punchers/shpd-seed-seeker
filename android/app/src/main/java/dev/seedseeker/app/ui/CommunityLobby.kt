// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL

data class PublicSearchListing(
    val room: String,
    val joinToken: String,
    val title: String,
    val helpers: Int,
    val searching: Boolean,
    val updatedAt: Long,
)

object CommunityLobby {
    const val DEFAULT_ORIGIN = "https://seedseeker.nerdcoder.xyz"
    private const val LOBBY_PATH = "/cluster/lobby"
    private const val TIMEOUT_MILLIS = 10_000
    internal const val MAX_RESPONSE_BYTES = 512 * 1024

    /**
     * Fetches the active public community searches from [origin].
     * Blocks — call from a background dispatcher.
     */
    fun fetch(origin: String = DEFAULT_ORIGIN): Result<List<PublicSearchListing>> = runCatching {
        val base = clusterOrigin(origin.trim().trimEnd('/'))
            ?: throw IOException("Invalid community lobby origin.")
        val connection = URL("$base$LOBBY_PATH").openConnection() as HttpURLConnection
        try {
            connection.instanceFollowRedirects = false
            connection.connectTimeout = TIMEOUT_MILLIS
            connection.readTimeout = TIMEOUT_MILLIS
            connection.useCaches = false
            connection.setRequestProperty("Accept", "application/json")
            connection.setRequestProperty("Cache-Control", "no-cache")
            if (connection.responseCode != 200) {
                throw IOException("Public lobby unavailable (HTTP ${connection.responseCode}).")
            }
            val body = connection.inputStream.use { readBoundedUtf8(it) }
            parseResponse(body)
        } finally {
            connection.disconnect()
        }
    }

    internal fun readBoundedUtf8(stream: InputStream, maxBytes: Int = MAX_RESPONSE_BYTES): String {
        val out = ByteArrayOutputStream()
        val buf = ByteArray(8192)
        var total = 0
        while (true) {
            val read = stream.read(buf)
            if (read == -1) break
            total += read
            if (total > maxBytes) {
                throw IOException("Public lobby response exceeded size limit.")
            }
            out.write(buf, 0, read)
        }
        return out.toByteArray().decodeToString()
    }

    fun parseResponse(json: String): List<PublicSearchListing> {
        val searches = JSONObject(json).optJSONArray("searches") ?: return emptyList()
        val seenRooms = HashSet<String>()
        return buildList(searches.length()) {
            for (index in 0 until searches.length()) {
                val entry = searches.optJSONObject(index) ?: continue
                val room = entry.stringOrNull("room")?.trim().orEmpty()
                val joinToken = entry.stringOrNull("joinToken")?.trim().orEmpty()
                val title = entry.stringOrNull("title")?.trim().orEmpty()
                if (!validRoomId(room) || !validClusterToken(joinToken) || title.isEmpty()) continue
                if (!seenRooms.add(room)) continue
                add(
                    PublicSearchListing(
                        room = room,
                        joinToken = joinToken,
                        title = title,
                        helpers = (entry.opt("helpers") as? Number)?.toInt()?.coerceAtLeast(0) ?: 0,
                        searching = entry.opt("searching") as? Boolean ?: false,
                        updatedAt = (entry.opt("updatedAt") as? Number)?.toLong() ?: 0L,
                    ),
                )
            }
        }
    }

    fun joinLink(origin: String, listing: PublicSearchListing): String {
        val base = clusterOrigin(origin.trim().trimEnd('/'))
            ?: throw IllegalArgumentException("Invalid lobby origin.")
        require(validRoomId(listing.room)) { "Invalid room identifier." }
        require(validClusterToken(listing.joinToken)) { "Invalid join token." }
        return "$base/join?room=${listing.room}#join=${listing.joinToken}"
    }

    private fun JSONObject.stringOrNull(key: String): String? =
        if (isNull(key)) null else opt(key) as? String
}
