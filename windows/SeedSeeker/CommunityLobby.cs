// SPDX-License-Identifier: GPL-3.0-or-later
using System.Net;
using System.Net.Http.Headers;
using System.Text;
using System.Text.Json;

namespace SeedSeeker;

/// <summary>An opt-in public search advertised in the community lobby.</summary>
public sealed record PublicSearchListing(
    string Room,
    string JoinToken,
    string Title,
    int Helpers,
    bool Searching,
    long UpdatedAt);

public static class CommunityLobby
{
    public const string DefaultOrigin = "https://seedseeker.nerdcoder.xyz";
    internal const int MaxResponseBytes = 512 * 1024;
    private const string LobbyPath = "/cluster/lobby";

    /// <summary>
    /// Cloud cluster origin, overridden by <c>SEED_SEEKER_CLOUD_ORIGIN</c> when
    /// set to a valid HTTP(S) origin.
    /// </summary>
    public static string Origin
    {
        get
        {
            var configured = Environment.GetEnvironmentVariable("SEED_SEEKER_CLOUD_ORIGIN")?.Trim().TrimEnd('/');
            return ClusterCommand.Origin(configured) ?? DefaultOrigin;
        }
    }

    /// <summary>
    /// Parses the JSON body returned by <c>GET /cluster/lobby</c>.
    /// Invalid or duplicate room entries are skipped.
    /// </summary>
    public static IReadOnlyList<PublicSearchListing> ParseResponse(string json)
    {
        using var document = JsonDocument.Parse(json);
        if (document.RootElement.ValueKind != JsonValueKind.Object ||
            !document.RootElement.TryGetProperty("searches", out var searches) ||
            searches.ValueKind != JsonValueKind.Array)
            return [];

        var listings = new List<PublicSearchListing>();
        var seenRooms = new HashSet<string>(StringComparer.Ordinal);
        foreach (var entry in searches.EnumerateArray())
        {
            if (entry.ValueKind != JsonValueKind.Object) continue;
            var room = ReadNonEmptyString(entry, "room");
            var joinToken = ReadNonEmptyString(entry, "joinToken");
            var title = ReadNonEmptyString(entry, "title");
            if (room is null || joinToken is null || title is null) continue;
            if (!ClusterCommand.ValidRoom(room) || !ClusterCommand.ValidToken(joinToken)) continue;
            if (!seenRooms.Add(room)) continue;

            var helpers = entry.TryGetProperty("helpers", out var helpersEl) &&
                          helpersEl.ValueKind == JsonValueKind.Number &&
                          helpersEl.TryGetInt32(out var count)
                ? Math.Max(0, count)
                : 0;
            var searching = entry.TryGetProperty("searching", out var searchingEl) &&
                            searchingEl.ValueKind == JsonValueKind.True;
            var updatedAt = entry.TryGetProperty("updatedAt", out var updatedEl) &&
                            updatedEl.ValueKind == JsonValueKind.Number &&
                            updatedEl.TryGetInt64(out var timestamp)
                ? timestamp
                : 0L;

            listings.Add(new PublicSearchListing(room, joinToken, title, helpers, searching, updatedAt));
        }
        return listings;
    }

    /// <summary>Builds the cluster helper join link for a public search listing.</summary>
    public static string JoinLink(string origin, PublicSearchListing listing)
    {
        var baseOrigin = origin.Trim().TrimEnd('/');
        var room = listing.Room.Trim();
        var token = listing.JoinToken.Trim();
        return string.IsNullOrEmpty(room)
            ? $"{baseOrigin}/join#join={token}"
            : $"{baseOrigin}/join?room={room}#join={token}";
    }

    /// <summary>Fetches active public searches from the community lobby.</summary>
    public static async Task<IReadOnlyList<PublicSearchListing>> FetchAsync(
        string? origin = null,
        CancellationToken ct = default)
    {
        using var handler = new HttpClientHandler { AllowAutoRedirect = false };
        return await FetchAsync(handler, origin, ct);
    }

    internal static async Task<IReadOnlyList<PublicSearchListing>> FetchAsync(
        HttpMessageHandler handler,
        string? origin = null,
        CancellationToken ct = default)
    {
        var resolved = string.IsNullOrWhiteSpace(origin)
            ? Origin
            : ClusterCommand.Origin(origin.Trim().TrimEnd('/'))
              ?? throw new ArgumentException("Invalid community lobby origin.", nameof(origin));
        using var client = new HttpClient(handler, disposeHandler: false) { Timeout = TimeSpan.FromSeconds(10) };
        using var request = new HttpRequestMessage(HttpMethod.Get, $"{resolved}{LobbyPath}");
        request.Headers.CacheControl = new CacheControlHeaderValue { NoCache = true };
        request.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
        using var response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, ct);
        if (response.StatusCode != HttpStatusCode.OK)
        {
            throw new HttpRequestException(
                $"Public lobby unavailable (HTTP {(int)response.StatusCode}).",
                null,
                response.StatusCode);
        }
        if (response.Content.Headers.ContentLength is > MaxResponseBytes)
            throw new InvalidDataException("Public lobby response exceeded size limit.");
        await using var stream = await response.Content.ReadAsStreamAsync(ct);
        var body = await ReadBoundedUtf8Async(stream, MaxResponseBytes, ct);
        return ParseResponse(body);
    }

    internal static async Task<string> ReadBoundedUtf8Async(
        Stream stream,
        int maxBytes = MaxResponseBytes,
        CancellationToken ct = default)
    {
        using var buffer = new MemoryStream();
        var chunk = new byte[8192];
        var total = 0;
        while (true)
        {
            var read = await stream.ReadAsync(chunk, ct);
            if (read == 0) break;
            total += read;
            if (total > maxBytes)
                throw new InvalidDataException("Public lobby response exceeded size limit.");
            buffer.Write(chunk, 0, read);
        }
        return Encoding.UTF8.GetString(buffer.GetBuffer(), 0, (int)buffer.Length);
    }

    private static string? ReadNonEmptyString(JsonElement element, string property)
    {
        if (!element.TryGetProperty(property, out var value) || value.ValueKind != JsonValueKind.String)
            return null;
        var text = value.GetString()?.Trim();
        return string.IsNullOrEmpty(text) ? null : text;
    }
}
