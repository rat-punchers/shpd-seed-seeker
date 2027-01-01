// SPDX-License-Identifier: GPL-3.0-or-later
using System.Globalization;
using System.Text.Json;

namespace SeedSeeker;

/// <summary>Both roles use the same JSON entry point.</summary>
internal sealed class ClusterCommand(Func<byte[], byte[]?> send)
{
    private static readonly JsonSerializerOptions Json = new() { PropertyNamingPolicy = JsonNamingPolicy.CamelCase };

    public static byte[]? NativeCommand(byte[] request)
    {
        var code = Native.seedfinder_cluster(request, (nuint)request.Length, out var ptr, out var len);
        return code == 0 ? NativeEngine.CopyAndFree(ptr, len) : null;
    }

    public T? Read<T>(object command) where T : class
    {
        var request = JsonSerializer.SerializeToUtf8Bytes(command, Json);
        try
        {
            if (send(request) is not { } bytes) return null;
            return JsonSerializer.Deserialize<T>(bytes, Json);
        }
        catch (JsonException) { return null; }
        catch (EntryPointNotFoundException) { return null; }
        finally { Array.Clear(request); }
    }

    public DiscoveryResponse? Discover() => Read<DiscoveryResponse>(new { type = "discover" });

    public ClusterSnapshot? Join(string address, string name, int capacity) =>
        Read<ClusterSnapshot>(new { type = "join", address, name, capacity });

    public ControllerSnapshot? Host(string? host, int port, string? name = null) =>
        Read<ControllerSnapshot>(new { type = "host", host, port, name });

    public GuildSnapshot? GuildStart(string? origin, int workers, VolunteerSchedule schedule) =>
        origin is not null
            ? Read<GuildSnapshot>(new { type = "guildStart", origin, workers, schedule })
            : Read<GuildSnapshot>(new { type = "guildStart", workers, schedule });

    public GuildSnapshot? GuildConfigure(int? workers = null, VolunteerSchedule? schedule = null) =>
        (workers, schedule) switch
        {
            ({ } w, { } s) => Read<GuildSnapshot>(new { type = "guildConfigure", workers = w, schedule = s }),
            ({ } w, null) => Read<GuildSnapshot>(new { type = "guildConfigure", workers = w }),
            (null, { } s) => Read<GuildSnapshot>(new { type = "guildConfigure", schedule = s }),
            _ => GuildStatus(),
        };

    public GuildSnapshot? GuildStatus() => Read<GuildSnapshot>(new { type = "guildStatus" });

    public GuildSnapshot? GuildStop() => Read<GuildSnapshot>(new { type = "guildStop" });

    // Only the origin belongs in UI, even if the pasted link is malformed.
    // Mirrors Rust wire.rs, Android ControllerStatus.kt, and Apple ClusterLink.swift.
    public static string? HostLink(string link) => Destination(link, "/#host=");

    public static string? Destination(string link, string marker)
    {
        if (link.Length > 4096 || link.Any(char.IsWhiteSpace) || link.Contains('\\')) return null;
        var hash = marker.IndexOf('#');
        if (hash < 0) return null;
        var path = marker[..hash];
        var fragmentPrefix = marker[hash..];
        var linkHash = link.IndexOf('#');
        if (linkHash < 1 || !link[linkHash..].StartsWith(fragmentPrefix, StringComparison.Ordinal)) return null;
        var token = link[(linkHash + fragmentPrefix.Length)..];
        if (!ValidToken(token)) return null;

        var beforeHash = link[..linkHash];
        var queryIndex = beforeHash.IndexOf('?');
        string beforeQuery;
        if (queryIndex >= 0)
        {
            var query = beforeHash[(queryIndex + 1)..];
            if (!query.StartsWith("room=", StringComparison.Ordinal)) return null;
            if (!ValidRoom(query[5..])) return null;
            beforeQuery = beforeHash[..queryIndex];
        }
        else beforeQuery = beforeHash;

        if (!beforeQuery.EndsWith(path, StringComparison.Ordinal)) return null;
        var origin = beforeQuery[..^path.Length];
        if (origin.Length == 0 || origin[^1] == '/') return null;
        return Origin(origin);
    }

    public static bool ValidToken(string token) => token.Length == 32 && token.All(IsTokenChar);
    public static bool ValidRoom(string room) => room.Length == 24 && room.All(IsTokenChar);

    private static bool IsTokenChar(char c) => char.IsAsciiLetterOrDigit(c) || c is '-' or '_';

    private static bool IsLocalHttpIpv4(string host)
    {
        var parts = host.Split('.');
        if (parts.Length != 4) return false;
        Span<int> octets = stackalloc int[4];
        for (var i = 0; i < 4; i++)
        {
            var part = parts[i];
            if (part.Length is 0 or > 3 || (part.Length > 1 && part[0] == '0')) return false;
            if (!part.All(char.IsAsciiDigit)) return false;
            var value = int.Parse(part, NumberStyles.None, CultureInfo.InvariantCulture);
            if (value is < 0 or > 255) return false;
            octets[i] = value;
        }
        var (o0, o1) = (octets[0], octets[1]);
        return o0 == 127
            || o0 == 10
            || (o0 == 172 && o1 is >= 16 and <= 31)
            || (o0 == 192 && o1 == 168)
            || (o0 == 100 && o1 is >= 64 and <= 127);
    }

    // Accepts open LAN/Tailnet addresses (192.168.1.20, 192.168.1.20:46003,
    // http://<local-ipv4>[:port][/join], https://<host>[:port][/join]) and
    // tokenized join links (https://<host>/join[?room=<id>]#join=<token>).
    public static string? JoinDestination(string address)
    {
        var trimmed = address.Trim();
        if (trimmed.Length is 0 or > 4096 || trimmed.Any(char.IsWhiteSpace) || trimmed.Contains('\\'))
            return null;
        if (trimmed.Contains('#'))
            return Destination(trimmed, "/join#join=");
        var candidate = trimmed.Contains("://", StringComparison.Ordinal)
            ? trimmed
            : IsLocalHttpIpv4(trimmed)
                ? $"http://{trimmed}:{HostSuggestion.DefaultPort}"
                : $"http://{trimmed}";
        if (candidate.EndsWith("/join", StringComparison.Ordinal) &&
            candidate.Length > 5 && candidate[^6] != '/')
        {
            candidate = candidate[..^5];
        }
        return Origin(candidate);
    }

    public static string? Origin(string? origin)
    {
        if (origin is null || origin.Length > 4096 || origin.Any(char.IsWhiteSpace) || origin.Contains('\\'))
            return null;
        var sep = origin.IndexOf("://", StringComparison.Ordinal);
        if (sep <= 0) return null;
        var scheme = origin[..sep].ToLowerInvariant();
        if (scheme is not ("http" or "https")) return null;

        var authority = origin[(sep + 3)..];
        if (authority.EndsWith('/')) authority = authority[..^1];
        if (authority.Length == 0 || authority.IndexOfAny(['/', '?', '#', '@', '%']) >= 0) return null;

        string rawHost;
        string? rawPort = null;
        if (authority[0] == '[')
        {
            var close = authority.IndexOf(']');
            if (close < 0) return null;
            rawHost = authority[..(close + 1)];
            var rest = authority[(close + 1)..];
            if (rest.Length > 0)
            {
                if (rest[0] != ':') return null;
                rawPort = rest[1..];
            }
        }
        else
        {
            var colon = authority.IndexOf(':');
            if (colon >= 0)
            {
                if (authority.LastIndexOf(':') != colon) return null;
                rawHost = authority[..colon];
                rawPort = authority[(colon + 1)..];
            }
            else rawHost = authority;
        }

        if (rawHost.Length == 0) return null;
        if (rawPort is not null)
        {
            if (rawPort.Length == 0 || !rawPort.All(char.IsAsciiDigit)
                || !int.TryParse(rawPort, NumberStyles.None, CultureInfo.InvariantCulture, out var port)
                || port is < 1 or > 65535)
                return null;
        }
        if (scheme == "http" && !IsLocalHttpIpv4(rawHost)) return null;

        if (!Uri.TryCreate(origin, UriKind.Absolute, out var uri) ||
            uri.Scheme is not ("http" or "https") || uri.UserInfo != "" || uri.Query != "" ||
            uri.AbsolutePath != "/" || uri.Fragment != "" || string.IsNullOrEmpty(uri.Host))
            return null;
        return uri.GetLeftPart(UriPartial.Authority);
    }

    // Also lets a pending leave reach the host after the panel has closed.
    public static void Shutdown()
    {
        try { NativeCommand("""{"type":"shutdown"}"""u8.ToArray()); }
        catch (EntryPointNotFoundException) { }
    }
}
