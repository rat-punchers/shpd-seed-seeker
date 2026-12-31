// SPDX-License-Identifier: GPL-3.0-or-later
import CoreImage
import Foundation
import ImageIO
import UniformTypeIdentifiers
import XCTest
@testable import SeedSeekerKit

final class CommunityLobbyTests: XCTestCase {
    private let roomA = "AbCdEfGhIjKlMnOpQrStUvWx"
    private let roomB = "1234567890abcdef12345678"
    private let roomC = "zzzzzzzzzzzzzzzzzzzzzzzz"
    private let tokenA = "0123456789abcdef0123456789abcdef"
    private let tokenB = "fedcba9876543210fedcba9876543210"

    func testParseResponseDecodesSortsAndFiltersInvalidListings() throws {
        let json = """
        {
          "searches": [
            {
              "room": "\(roomC)",
              "joinToken": "\(tokenA)",
              "title": "Waiting room",
              "helpers": 0,
              "searching": false,
              "updatedAt": 5000
            },
            {
              "room": "\(roomB)",
              "joinToken": "\(tokenB)",
              "title": "  Busy search  ",
              "helpers": 3,
              "searching": true,
              "updatedAt": 9000
            },
            {
              "room": "\(roomA)",
              "joinToken": "\(tokenA)",
              "title": "Needs helpers",
              "helpers": 1,
              "searching": true,
              "updatedAt": 4000
            },
            {
              "room": "too-short",
              "joinToken": "\(tokenA)",
              "title": "Invalid room",
              "helpers": 0,
              "searching": true,
              "updatedAt": 9999
            },
            {
              "room": "\(roomA)",
              "joinToken": "short-token",
              "title": "Invalid token",
              "helpers": 0,
              "searching": true,
              "updatedAt": 9999
            },
            {
              "room": "aaaaaaaaaaaaaaaaaaaaaaaa",
              "joinToken": "\(tokenA)",
              "title": "   ",
              "helpers": 0,
              "searching": true,
              "updatedAt": 9999
            },
            {
              "room": "bbbbbbbbbbbbbbbbbbbbbbbb",
              "joinToken": "\(tokenA)",
              "title": "Negative helpers",
              "helpers": -1,
              "searching": true,
              "updatedAt": 9999
            }
          ]
        }
        """

        let listings = try CommunityLobby.parseResponse(Data(json.utf8))
        XCTAssertEqual(listings.map(\.id), [roomA, roomB, roomC])
        XCTAssertEqual(listings[0].title, "Needs helpers")
        XCTAssertEqual(listings[1].title, "Busy search")
        XCTAssertTrue(listings[0].searching)
        XCTAssertFalse(listings[2].searching)
    }

    func testParseResponseDeduplicatesRoomsKeepingNewestAndHandlesMissingField() throws {
        let duplicateJSON = """
        {
          "searches": [
            {
              "room": "\(roomA)",
              "joinToken": "\(tokenA)",
              "title": "Older",
              "helpers": 2,
              "searching": false,
              "updatedAt": 100
            },
            {
              "room": "\(roomA)",
              "joinToken": "\(tokenB)",
              "title": "Newer",
              "helpers": 4,
              "searching": true,
              "updatedAt": 200
            }
          ]
        }
        """
        let deduped = try CommunityLobby.parseResponse(Data(duplicateJSON.utf8))
        XCTAssertEqual(deduped.count, 1)
        XCTAssertEqual(deduped.first?.title, "Newer")
        XCTAssertEqual(deduped.first?.joinToken, tokenB)

        let empty = try CommunityLobby.parseResponse(Data("{}".utf8))
        XCTAssertEqual(empty, [])

        XCTAssertThrowsError(try CommunityLobby.parseResponse(Data("not json".utf8)))
    }

    func testJoinLinkConstructionAndOriginResolution() {
        let listing = PublicSearchListing(
            room: roomA,
            joinToken: tokenA,
            title: "Hunt",
            helpers: 1,
            searching: true,
            updatedAt: 1000
        )
        XCTAssertEqual(
            CommunityLobby.joinLink(origin: "https://seedseeker.nerdcoder.xyz/", listing: listing),
            "https://seedseeker.nerdcoder.xyz/join?room=\(roomA)#join=\(tokenA)"
        )
        XCTAssertEqual(
            CommunityLobby.joinLink(origin: "https://example.test:8443", listing: listing),
            "https://example.test:8443/join?room=\(roomA)#join=\(tokenA)"
        )

        XCTAssertEqual(CommunityLobby.resolvedOrigin(environment: [:]), CommunityLobby.defaultOrigin)
        XCTAssertEqual(
            CommunityLobby.resolvedOrigin(environment: [
                CommunityLobby.originEnvironmentKey: "  https://staging.example.test/  ",
            ]),
            "https://staging.example.test"
        )
        XCTAssertEqual(
            CommunityLobby.resolvedOrigin(environment: [
                CommunityLobby.originEnvironmentKey: "ftp://bad.example.test",
            ]),
            CommunityLobby.defaultOrigin
        )
    }

    func testClusterLinkAcceptsCloudRoomJoinLinkAndRejectsMalformedQueries() {
        let listing = PublicSearchListing(
            room: roomA,
            joinToken: tokenA,
            title: "Hunt",
            helpers: 2,
            searching: true,
            updatedAt: 1000
        )
        let valid = CommunityLobby.joinLink(origin: CommunityLobby.defaultOrigin, listing: listing)
        let parsed = ClusterLink.parseJoin(valid)
        XCTAssertEqual(parsed?.origin, CommunityLobby.defaultOrigin)
        XCTAssertEqual(parsed?.value, valid)
        XCTAssertEqual(parsed.map(String.init(describing:)), CommunityLobby.defaultOrigin)
        XCTAssertFalse(parsed.map(String.init(describing:))?.contains("#join=") ?? true)

        XCTAssertNotNil(ClusterLink.parseJoin("http://127.0.0.1:46003/join#join=\(tokenA)"))
        XCTAssertNotNil(ClusterLink.parseJoin("http://100.64.0.1:46003/join#join=\(tokenA)"))
        XCTAssertEqual(ClusterLink.parseJoin("192.168.1.20")?.origin, "http://192.168.1.20:46003")
        XCTAssertEqual(ClusterLink.parseJoin("192.168.1.20:46003")?.origin, "http://192.168.1.20:46003")
        XCTAssertEqual(ClusterLink.parseJoin("http://192.168.1.20:46003/join")?.origin, "http://192.168.1.20:46003")
        XCTAssertEqual(ClusterLink.parseJoin("https://host.ts.net/join")?.origin, "https://host.ts.net")
        XCTAssertNil(ClusterLink.parseJoin("https://unrelated.example"))
        XCTAssertNil(ClusterLink.parseJoin("https://seedseeker.nerdcoder.xyz/join?room=\(roomA)"))
        XCTAssertNil(ClusterLink.parseJoin("8.8.8.8:46003"))
        XCTAssertNil(ClusterLink.parseJoin("https://seedseeker.nerdcoder.xyz:0/join#join=\(tokenA)"))
        XCTAssertNil(ClusterLink.parseJoin("http://example.com/join#join=\(tokenA)"))
        XCTAssertNil(ClusterLink.parseJoin("http://8.8.8.8:46003/join#join=\(tokenA)"))
        XCTAssertNil(ClusterLink("https://seedseeker.nerdcoder.xyz/join?room=short#join=\(tokenA)", kind: .join))
        XCTAssertNil(ClusterLink("https://seedseeker.nerdcoder.xyz/join?room=\(roomA)&extra=1#join=\(tokenA)", kind: .join))
        XCTAssertNil(ClusterLink("https://seedseeker.nerdcoder.xyz/join?other=\(roomA)#join=\(tokenA)", kind: .join))
        XCTAssertNil(ClusterLink("https://seedseeker.nerdcoder.xyz/join?#join=\(tokenA)", kind: .join))
    }

    @MainActor
    func testClusterSessionJoinHelperAcceptsCloudRoomLink() throws {
        let commands = ClusterCommands()
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        let listing = PublicSearchListing(
            room: roomA,
            joinToken: tokenA,
            title: "Hunt",
            helpers: 0,
            searching: true,
            updatedAt: 1000
        )
        let link = CommunityLobby.joinLink(origin: CommunityLobby.defaultOrigin, listing: listing)
        session.joinHelper(link: link)

        XCTAssertEqual(session.role, .help)
        XCTAssertNotNil(session.helper.status)
        XCTAssertEqual(session.helper.host, CommunityLobby.defaultOrigin)
        XCTAssertEqual(commands.requests.first?["type"] as? String, "join")
        XCTAssertEqual(commands.requests.first?["address"] as? String, link)
        session.shutdown()
    }

    func testQrDecoderRecoversCloudJoinLinkFromGeneratedQrImage() throws {
        let listing = PublicSearchListing(
            room: roomA,
            joinToken: tokenA,
            title: "Hunt",
            helpers: 1,
            searching: true,
            updatedAt: 1000
        )
        let expected = CommunityLobby.joinLink(origin: CommunityLobby.defaultOrigin, listing: listing)

        let filter = try XCTUnwrap(CIFilter(name: "CIQRCodeGenerator"))
        filter.setValue(Data(expected.utf8), forKey: "inputMessage")
        filter.setValue("M", forKey: "inputCorrectionLevel")
        let scaled = try XCTUnwrap(filter.outputImage).transformed(by: CGAffineTransform(scaleX: 8, y: 8))
        let paddedRect = scaled.extent.insetBy(dx: -32, dy: -32)
        let background = CIImage(color: .white).cropped(to: paddedRect)
        let composited = scaled.composited(over: background)

        let ciContext = CIContext()
        let cgImage = try XCTUnwrap(ciContext.createCGImage(composited, from: paddedRect))
        let pngData = NSMutableData()
        let destination = try XCTUnwrap(
            CGImageDestinationCreateWithData(pngData, UTType.png.identifier as CFString, 1, nil)
        )
        CGImageDestinationAddImage(destination, cgImage, nil)
        XCTAssertTrue(CGImageDestinationFinalize(destination))

        XCTAssertEqual(QrDecoder.decode(imageData: pngData as Data), expected)
        XCTAssertNil(QrDecoder.decode(imageData: Data()))
    }
}
