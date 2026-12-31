// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import org.json.JSONException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.IOException

class CommunityLobbyTest {
    private val validRoomA = "ABCDEFGHIJKLMNOPQRSTUVWX"
    private val validRoomB = "0123456789abcdefghij_-AB"
    private val validTokenA = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    private val validTokenB = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"

    @Test
    fun parseResponseParsesValidListings() {
        val json = """
            {
              "searches": [
                {
                  "room": "$validRoomA",
                  "joinToken": "$validTokenA",
                  "title": "  RoW +3 early sewers  ",
                  "helpers": 4,
                  "searching": true,
                  "updatedAt": 1735564800000
                },
                {
                  "room": "$validRoomB",
                  "joinToken": "$validTokenB",
                  "title": "Fireblast +3 hunt",
                  "helpers": 0,
                  "searching": false,
                  "updatedAt": 1735564700000
                }
              ]
            }
        """.trimIndent()

        val result = CommunityLobby.parseResponse(json)
        assertEquals(
            listOf(
                PublicSearchListing(
                    room = validRoomA,
                    joinToken = validTokenA,
                    title = "RoW +3 early sewers",
                    helpers = 4,
                    searching = true,
                    updatedAt = 1735564800000L,
                ),
                PublicSearchListing(
                    room = validRoomB,
                    joinToken = validTokenB,
                    title = "Fireblast +3 hunt",
                    helpers = 0,
                    searching = false,
                    updatedAt = 1735564700000L,
                ),
            ),
            result,
        )
    }

    @Test
    fun parseResponseHandlesEmptyMissingAndMalformedEntries() {
        assertEquals(emptyList<PublicSearchListing>(), CommunityLobby.parseResponse("""{"searches":[]}"""))
        assertEquals(emptyList<PublicSearchListing>(), CommunityLobby.parseResponse("""{}"""))

        val mixed = """
            {
              "searches": [
                "not-an-object",
                {"room": null, "joinToken": "$validTokenA", "title": "Missing room"},
                {"room": "$validRoomA", "joinToken": "", "title": "Empty token"},
                {"room": "$validRoomA", "joinToken": "$validTokenA", "title": "   "},
                {"room": "$validRoomA", "joinToken": "$validTokenA", "title": "Valid", "helpers": -3}
              ]
            }
        """.trimIndent()
        val parsed = CommunityLobby.parseResponse(mixed)
        assertEquals(1, parsed.size)
        assertEquals("Valid", parsed.single().title)
        assertEquals(0, parsed.single().helpers)
        assertEquals(false, parsed.single().searching)
        assertEquals(0L, parsed.single().updatedAt)
    }

    @Test
    fun parseResponseDeduplicatesDuplicateRoomIds() {
        val json = """
            {
              "searches": [
                {"room": "$validRoomA", "joinToken": "$validTokenA", "title": "First", "helpers": 1, "searching": true, "updatedAt": 100},
                {"room": "$validRoomA", "joinToken": "$validTokenB", "title": "Duplicate", "helpers": 5, "searching": false, "updatedAt": 200},
                {"room": "$validRoomB", "joinToken": "$validTokenB", "title": "Second", "helpers": 2, "searching": true, "updatedAt": 150}
              ]
            }
        """.trimIndent()
        val parsed = CommunityLobby.parseResponse(json)
        assertEquals(listOf(validRoomA, validRoomB), parsed.map { it.room })
        assertEquals("First", parsed.first().title)
    }

    @Test
    fun parseResponseThrowsOnInvalidJson() {
        assertThrows(JSONException::class.java) {
            CommunityLobby.parseResponse("not json")
        }
    }

    @Test
    fun joinLinkBuildsValidClusterJoinUrlAndNormalizesTrailingSlash() {
        val listing = PublicSearchListing(
            room = validRoomA,
            joinToken = validTokenA,
            title = "Hunt",
            helpers = 1,
            searching = true,
            updatedAt = 123L,
        )
        val link = CommunityLobby.joinLink(CommunityLobby.DEFAULT_ORIGIN, listing)
        assertEquals(
            "https://seedseeker.nerdcoder.xyz/join?room=$validRoomA#join=$validTokenA",
            link,
        )
        assertEquals(
            link,
            CommunityLobby.joinLink("${CommunityLobby.DEFAULT_ORIGIN}/", listing),
        )
        assertEquals(CommunityLobby.DEFAULT_ORIGIN, clusterOrigin(link, "join"))
        assertNull(clusterOrigin("https://seedseeker.nerdcoder.xyz/join?room=short#join=$validTokenA", "join"))
        assertNull(clusterOrigin("https://seedseeker.nerdcoder.xyz/join?other=$validRoomA#join=$validTokenA", "join"))
    }

    @Test
    fun helperSessionDirectJoinAcceptsLobbyJoinLink() {
        val sent = mutableListOf<String>()
        val session = HelperSession(4) { bytes ->
            sent += bytes.decodeToString()
            """{"state":"connecting","name":"Phone","workers":0,"capacity":2,"active":0,"tested":0,"matches":0,"rate":0.0,"error":null}"""
                .encodeToByteArray()
        }
        val listing = PublicSearchListing(validRoomA, validTokenA, "Hunt", 2, true, 100L)
        val link = CommunityLobby.joinLink(CommunityLobby.DEFAULT_ORIGIN, listing)

        session.join(link, "Phone", 2)

        assertTrue(session.status.helping)
        assertEquals(CommunityLobby.DEFAULT_ORIGIN, session.origin)
        assertEquals(1, sent.size)
        assertNotNull(sent.single().takeIf { link in it && "\"capacity\":2" in it && "\"name\":\"Phone\"" in it })
    }

    @Test
    fun qrDecodeRoundTripsClusterJoinLinkFromRgbAndYuv() {
        val listing = PublicSearchListing(validRoomA, validTokenA, "Hunt", 2, true, 100L)
        val link = CommunityLobby.joinLink(CommunityLobby.DEFAULT_ORIGIN, listing)
        val size = 256
        val matrix = QRCodeWriter().encode(link, BarcodeFormat.QR_CODE, size, size)

        val rgb = IntArray(size * size) { index ->
            if (matrix.get(index % size, index / size)) 0xFF000000.toInt() else 0xFFFFFFFF.toInt()
        }
        val yuv = ByteArray(size * size) { index ->
            if (matrix.get(index % size, index / size)) 0x10.toByte() else 0xEB.toByte()
        }
        val invertedRgb = IntArray(size * size) { index ->
            if (matrix.get(index % size, index / size)) 0xFFFFFFFF.toInt() else 0xFF000000.toInt()
        }

        assertEquals(link, decodeQrFromRgb(rgb, size, size))
        assertEquals(link, decodeQrFromYuv(yuv, size, size))
        assertEquals(link, decodeQrFromRgb(invertedRgb, size, size))
        assertNull(decodeQrFromYuv(ByteArray(size * size) { 0x80.toByte() }, size, size))
        assertNull(decodeQrFromRgb(IntArray(0), 0, 0))
    }

    @Test
    fun clusterOriginEnforcesPortLocalHttpAndTokenValidation() {
        val base64Token = "AbCdEfGhIjKlMnOpQrStUvWxYz0123_-"
        assertEquals("https://seedseeker.nerdcoder.xyz", parseJoinLink("https://seedseeker.nerdcoder.xyz/join?room=$validRoomA#join=$base64Token"))
        assertEquals("http://127.0.0.1:46003", parseJoinLink("http://127.0.0.1:46003/join#join=$validTokenA"))
        assertEquals("http://100.64.1.2:46003", parseJoinLink("http://100.64.1.2:46003/join#join=$validTokenA"))
        assertEquals("http://172.16.0.1:46003", parseJoinLink("http://172.16.0.1:46003/join#join=$validTokenA"))

        for (bad in listOf(
            "https://seedseeker.nerdcoder.xyz:0/join#join=$validTokenA",
            "http://example.com/join#join=$validTokenA",
            "http://8.8.8.8:46003/join#join=$validTokenA",
            "http://172.32.0.1:46003/join#join=$validTokenA",
            "http://100.128.0.1:46003/join#join=$validTokenA",
            "https://seedseeker.nerdcoder.xyz/join#join=short",
            "https://seedseeker.nerdcoder.xyz/join#join=${validTokenA}extra",
            "https://seedseeker.nerdcoder.xyz/join#join=${validTokenA.dropLast(1)}!",
        )) {
            assertNull("Expected rejection for $bad", parseJoinLink(bad))
        }
    }

    @Test
    fun lobbyBoundsResponseSizeAndValidatesRoomAndToken() {
        val ok = ByteArray(1024) { 'a'.code.toByte() }
        assertEquals(1024, CommunityLobby.readBoundedUtf8(ByteArrayInputStream(ok), maxBytes = 1024).length)
        val tooBig = ByteArray(1025) { 'a'.code.toByte() }
        assertThrows(IOException::class.java) {
            CommunityLobby.readBoundedUtf8(ByteArrayInputStream(tooBig), maxBytes = 1024)
        }
        assertThrows(IllegalArgumentException::class.java) {
            CommunityLobby.joinLink(
                CommunityLobby.DEFAULT_ORIGIN,
                PublicSearchListing("bad-room", validTokenA, "Hunt", 0, true, 0L),
            )
        }
        assertThrows(IllegalArgumentException::class.java) {
            CommunityLobby.joinLink(
                CommunityLobby.DEFAULT_ORIGIN,
                PublicSearchListing(validRoomA, "bad-token", "Hunt", 0, true, 0L),
            )
        }
    }

    @Test
    fun computeInSampleSizeTargetsAtMost1600PxWithPowersOfTwo() {
        assertEquals(1, computeInSampleSize(1200, 900))
        assertEquals(1, computeInSampleSize(1600, 1600))
        assertEquals(2, computeInSampleSize(3200, 2400))
        assertEquals(4, computeInSampleSize(4000, 3000))
        assertEquals(8, computeInSampleSize(12000, 9000))
    }

    @Test
    fun pendingShareLinkHidesTokenAndClearsState() {
        val pending = PendingShareLink()
        val link = "https://custom.example/join?room=$validRoomA#join=$validTokenA"
        assertTrue(pending.set(link))
        assertEquals("https://custom.example", pending.origin)
        assertNull(pending.error)
        assertFalse(pending.toString().contains(validTokenA))
        assertEquals(link, pending.take())
        assertNull(pending.origin)
        assertNull(pending.take())

        assertFalse(pending.set("http://evil.example/join#join=$validTokenA"))
        assertNull(pending.origin)
        assertNotNull(pending.error)
        pending.clear()
        assertNull(pending.error)
    }
}
