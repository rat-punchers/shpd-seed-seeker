// SPDX-License-Identifier: GPL-3.0-or-later
using System.Net;
using System.Text;
using System.Text.Json;
using Xunit;

namespace SeedSeeker.Tests;

public sealed class CommunityLobbyTests
{
    private const string Room = "AbCdEfGhIjKlMnOpQrStUvWx";
    private const string RoomB = "zyxwvutsrqponmlkjihgfedc";
    private const string Token = "0123456789abcdef0123456789abcdef";
    private const string TokenB = "fedcba9876543210fedcba9876543210";

    [Fact]
    public void ParsesPublicSearchListings()
    {
        var json = $$"""
        {
          "searches": [
            {
              "room": "{{Room}}",
              "joinToken": "{{Token}}",
              "title": "Ring of Wealth +3 Hunt",
              "helpers": 4,
              "searching": true,
              "updatedAt": 1735560000123
            },
            {
              "room": "{{RoomB}}",
              "joinToken": "{{TokenB}}",
              "title": "  Waiting Hunt  ",
              "helpers": 0,
              "searching": false,
              "updatedAt": 1735559999000
            }
          ]
        }
        """;

        var listings = CommunityLobby.ParseResponse(json);

        Assert.Equal(2, listings.Count);
        Assert.Equal(
            new PublicSearchListing(Room, Token, "Ring of Wealth +3 Hunt", 4, true, 1735560000123),
            listings[0]);
        Assert.Equal(
            new PublicSearchListing(RoomB, TokenB, "Waiting Hunt", 0, false, 1735559999000),
            listings[1]);
    }

    [Fact]
    public void HandlesEmptyOrMissingSearchesArray()
    {
        Assert.Empty(CommunityLobby.ParseResponse("""{"searches":[]}"""));
        Assert.Empty(CommunityLobby.ParseResponse("""{}"""));
        Assert.Empty(CommunityLobby.ParseResponse("""{"searches":null}"""));
        Assert.Empty(CommunityLobby.ParseResponse("""[]"""));
    }

    [Fact]
    public void SkipsMalformedEntriesInvalidIdsDuplicatesAndClampsNegativeHelperCounts()
    {
        var json = $$"""
        {
          "searches": [
            "not-an-object",
            { "room": "", "joinToken": "{{Token}}", "title": "No Room" },
            { "room": "short-room", "joinToken": "{{Token}}", "title": "Short Room" },
            { "room": "{{Room}}", "joinToken": "", "title": "No Token" },
            { "room": "{{Room}}", "joinToken": "short-token", "title": "Short Token" },
            { "room": "{{Room}}", "joinToken": "{{Token}}", "title": "   " },
            {
              "room": "{{Room}}",
              "joinToken": "{{Token}}",
              "title": "Valid Entry",
              "helpers": -3
            },
            {
              "room": "{{Room}}",
              "joinToken": "{{TokenB}}",
              "title": "Duplicate Room Entry",
              "helpers": 5
            }
          ]
        }
        """;

        var listings = CommunityLobby.ParseResponse(json);

        var listing = Assert.Single(listings);
        Assert.Equal(new PublicSearchListing(Room, Token, "Valid Entry", 0, false, 0), listing);
    }

    [Fact]
    public void ThrowsOnInvalidJson()
    {
        Assert.ThrowsAny<JsonException>(() => CommunityLobby.ParseResponse("not json"));
    }

    [Fact]
    public void BuildsJoinLinkAcceptedByClusterHelper()
    {
        var listing = new PublicSearchListing(Room, Token, "Community Hunt", 2, true, 123);

        var link = CommunityLobby.JoinLink("https://seedseeker.nerdcoder.xyz/", listing);

        Assert.Equal($"https://seedseeker.nerdcoder.xyz/join?room={Room}#join={Token}", link);
        Assert.Equal("https://seedseeker.nerdcoder.xyz", ClusterHelper.Destination(link));
    }

    [Fact]
    public void BuildsRoomlessJoinLinkWhenRoomIsEmpty()
    {
        var listing = new PublicSearchListing("", Token, "LAN Hunt", 1, true, 0);

        var link = CommunityLobby.JoinLink("http://127.0.0.1:46003", listing);

        Assert.Equal($"http://127.0.0.1:46003/join#join={Token}", link);
        Assert.Equal("http://127.0.0.1:46003", ClusterHelper.Destination(link));
    }

    [Fact]
    public async Task FetchRejectsRedirectsAndOversizedResponses()
    {
        using var redirectHandler = new StubHandler(_ => new HttpResponseMessage(HttpStatusCode.Found)
        {
            Headers = { Location = new Uri("https://evil.example/cluster/lobby") },
        });
        await Assert.ThrowsAsync<HttpRequestException>(() =>
            CommunityLobby.FetchAsync(redirectHandler, "https://seedseeker.nerdcoder.xyz"));

        var oversized = new byte[CommunityLobby.MaxResponseBytes + 1];
        Array.Fill(oversized, (byte)'a');
        using var oversizedHandler = new StubHandler(_ => new HttpResponseMessage(HttpStatusCode.OK)
        {
            Content = new StreamContent(new MemoryStream(oversized)),
        });
        await Assert.ThrowsAsync<InvalidDataException>(() =>
            CommunityLobby.FetchAsync(oversizedHandler, "https://seedseeker.nerdcoder.xyz"));

        var exact = new byte[1024];
        Array.Fill(exact, (byte)'x');
        var read = await CommunityLobby.ReadBoundedUtf8Async(new MemoryStream(exact), 1024);
        Assert.Equal(1024, read.Length);
        await Assert.ThrowsAsync<InvalidDataException>(() =>
            CommunityLobby.ReadBoundedUtf8Async(new MemoryStream(new byte[1025]), 1024));
    }

    private sealed class StubHandler(Func<HttpRequestMessage, HttpResponseMessage> respond) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken) =>
            Task.FromResult(respond(request));
    }
}
