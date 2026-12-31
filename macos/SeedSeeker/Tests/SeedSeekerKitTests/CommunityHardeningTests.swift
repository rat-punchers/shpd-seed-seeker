// SPDX-License-Identifier: GPL-3.0-or-later
import CoreImage
import Foundation
import ImageIO
import UniformTypeIdentifiers
import XCTest
@testable import SeedSeekerKit

private final class StubLobbyURLProtocol: URLProtocol, @unchecked Sendable {
    nonisolated(unsafe) static var handler: ((URLRequest) -> (HTTPURLResponse, Data, URL?))?

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }

    override func startLoading() {
        guard let handler = Self.handler else {
            client?.urlProtocol(self, didFailWithError: URLError(.badServerResponse))
            return
        }
        let (response, data, redirectLocation) = handler(request)
        if let redirectLocation {
            var next = URLRequest(url: redirectLocation)
            next.httpMethod = "GET"
            client?.urlProtocol(self, wasRedirectedTo: next, redirectResponse: response)
            client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            client?.urlProtocolDidFinishLoading(self)
            return
        }
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        if !data.isEmpty { client?.urlProtocol(self, didLoad: data) }
        client?.urlProtocolDidFinishLoading(self)
    }

    override func stopLoading() {}
}

final class CommunityHardeningTests: XCTestCase {
    private let roomA = "AbCdEfGhIjKlMnOpQrStUvWx"
    private let tokenA = "0123456789abcdef0123456789abcdef"
    private let hostToken = "fedcba9876543210fedcba9876543210"

    func testClusterLinkAndHelperHostRedactSecretsInDebugDescriptions() throws {
        let joinURL = "https://seedseeker.nerdcoder.xyz/join?room=\(roomA)#join=\(tokenA)"
        let hostURL = "http://127.0.0.1:46003/#host=\(hostToken)"

        let joinLink = try XCTUnwrap(ClusterLink.parseJoin(joinURL))
        let hostLink = try XCTUnwrap(ClusterLink(hostURL, kind: .host))

        for rendered in [
            String(describing: joinLink),
            String(reflecting: joinLink),
            String(describing: hostLink),
            String(reflecting: hostLink),
            ClusterLink.displayHost(for: joinURL),
        ] {
            XCTAssertFalse(rendered.contains(tokenA))
            XCTAssertFalse(rendered.contains(hostToken))
            XCTAssertFalse(rendered.contains("#join="))
            XCTAssertFalse(rendered.contains("#host="))
        }
        XCTAssertTrue(String(reflecting: joinLink).contains("https://seedseeker.nerdcoder.xyz"))
        XCTAssertTrue(String(reflecting: hostLink).contains("http://127.0.0.1:46003"))
        XCTAssertEqual(ClusterLink.displayHost(for: joinURL), "https://seedseeker.nerdcoder.xyz")
        XCTAssertEqual(ClusterLink.displayHost(for: "192.168.1.20:46003"), "192.168.1.20:46003")
    }

    func testQrDecoderPrefersValidSeedSeekerLinkInMultiQrImage() throws {
        let validLink = "https://seedseeker.nerdcoder.xyz/join?room=\(roomA)#join=\(tokenA)"
        XCTAssertEqual(
            QrDecoder.selectPayload(from: ["https://unrelated.example", validLink]),
            validLink
        )
        XCTAssertEqual(
            QrDecoder.selectPayload(from: ["https://unrelated.example", "plain text"]),
            "https://unrelated.example"
        )
        XCTAssertNil(QrDecoder.selectPayload(from: []))

        let qr1 = try makeQrImage(payload: "https://unrelated.example/banner")
        let qr2 = try makeQrImage(payload: validLink)
        let gap: CGFloat = 64
        let shifted2 = qr2.transformed(by: CGAffineTransform(translationX: qr1.extent.width + gap, y: 0))
        let canvas = qr1.extent.union(shifted2.extent).insetBy(dx: -32, dy: -32)
        let white = CIImage(color: .white).cropped(to: canvas)
        let combined = shifted2.composited(over: qr1.composited(over: white))

        let png = try encodePng(combined, extent: canvas)
        let all = QrDecoder.decodeAll(imageData: png)
        XCTAssertEqual(all.count, 2)
        XCTAssertEqual(QrDecoder.decode(imageData: png), validLink)
    }

    func testLobbyFetchRejectsRedirectsAndOversizedBodies() async throws {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [StubLobbyURLProtocol.self]
        let session = URLSession(configuration: config)
        defer {
            StubLobbyURLProtocol.handler = nil
            session.invalidateAndCancel()
        }

        // 302 redirect must NOT be followed and must fail as unavailable(302).
        StubLobbyURLProtocol.handler = { req in
            let target = URL(string: "https://evil.example/cluster/lobby")!
            let resp = HTTPURLResponse(
                url: req.url!,
                statusCode: 302,
                httpVersion: "HTTP/1.1",
                headerFields: ["Location": target.absoluteString]
            )!
            return (resp, Data(), target)
        }
        do {
            _ = try await CommunityLobby.fetch(origin: CommunityLobby.defaultOrigin, session: session)
            XCTFail("Expected redirect rejection")
        } catch let error as CommunityLobbyError {
            XCTAssertEqual(error, .unavailable(statusCode: 302))
        }

        // Response exceeding 512 KiB must fail with .responseTooLarge.
        let oversized = Data(repeating: UInt8(ascii: "a"), count: CommunityLobby.maxResponseBytes + 1)
        StubLobbyURLProtocol.handler = { req in
            let resp = HTTPURLResponse(
                url: req.url!,
                statusCode: 200,
                httpVersion: "HTTP/1.1",
                headerFields: ["Content-Type": "application/json"]
            )!
            return (resp, oversized, nil)
        }
        do {
            _ = try await CommunityLobby.fetch(origin: CommunityLobby.defaultOrigin, session: session)
            XCTFail("Expected responseTooLarge error")
        } catch let error as CommunityLobbyError {
            XCTAssertEqual(error, .responseTooLarge)
        }
    }

    @MainActor
    func testClusterHelperPersistsActiveTitleAndCommunityWorkers() throws {
        let commands = ClusterCommands()
        let session = ClusterSession(deviceName: "Mac", command: commands.send)
        session.helper.communityWorkers = 1
        session.helper.capacity = 1
        session.helper.activeTitle = "RoW +3 Hunt"

        let listing = PublicSearchListing(
            room: roomA, joinToken: tokenA, title: "RoW +3 Hunt",
            helpers: 1, searching: true, updatedAt: 100
        )
        session.joinHelper(link: CommunityLobby.joinLink(origin: CommunityLobby.defaultOrigin, listing: listing))
        XCTAssertEqual(session.helper.activeTitle, "RoW +3 Hunt")
        XCTAssertEqual(session.helper.communityWorkers, 1)
        XCTAssertEqual(session.helper.host, CommunityLobby.defaultOrigin)

        session.helper.stop()
        XCTAssertNil(session.helper.activeTitle)
        XCTAssertEqual(session.helper.communityWorkers, 1)
        session.shutdown()
    }

    private func makeQrImage(payload: String) throws -> CIImage {
        let filter = try XCTUnwrap(CIFilter(name: "CIQRCodeGenerator"))
        filter.setValue(Data(payload.utf8), forKey: "inputMessage")
        filter.setValue("M", forKey: "inputCorrectionLevel")
        return try XCTUnwrap(filter.outputImage).transformed(by: CGAffineTransform(scaleX: 6, y: 6))
    }

    private func encodePng(_ image: CIImage, extent: CGRect) throws -> Data {
        let cgImage = try XCTUnwrap(CIContext().createCGImage(image, from: extent))
        let out = NSMutableData()
        let dest = try XCTUnwrap(CGImageDestinationCreateWithData(out, UTType.png.identifier as CFString, 1, nil))
        CGImageDestinationAddImage(dest, cgImage, nil)
        XCTAssertTrue(CGImageDestinationFinalize(dest))
        return out as Data
    }
}
