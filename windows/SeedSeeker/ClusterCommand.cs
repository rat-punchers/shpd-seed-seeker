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

    // Only the origin belongs in UI, even if the pasted link is malformed.
    // Rust checks token length and enforces network restrictions before use.
    public static string? HostLink(string link)
    {
        const string marker = "/#host=";
        var index = link.IndexOf(marker, StringComparison.Ordinal);
        if (index < 1 || link[index - 1] == '/' || link.Length > 4096 || index + marker.Length == link.Length ||
            !link[(index + marker.Length)..].All(c => char.IsAsciiLetterOrDigit(c) || c is '-' or '_')) return null;
        return Origin(link[..index]);
    }

    // Accepts 192.168.1.20, 192.168.1.20:46003, http://<ipv4>[:port][/join], or https://<host>[:port][/join].
    // Rust enforces private-IPv4 restrictions for HTTP targets.
    public static string? JoinDestination(string address)
    {
        var trimmed = address.Trim();
        if (trimmed.Length is 0 or > 4096 || trimmed.Any(char.IsWhiteSpace) || trimmed.Contains('\\'))
            return null;
        var candidate = trimmed.Contains("://", StringComparison.Ordinal)
            ? trimmed
            : IsDottedIpv4(trimmed)
                ? $"http://{trimmed}:{HostSuggestion.DefaultPort}"
                : $"http://{trimmed}";
        if (!Uri.TryCreate(candidate, UriKind.Absolute, out var uri) ||
            uri.Scheme is not ("http" or "https") || uri.UserInfo != "" || uri.Query != "" ||
            uri.Fragment != "" || uri.AbsolutePath is not ("/" or "/join") ||
            string.IsNullOrEmpty(uri.Host) || uri.Port is < 1 or > 65535)
        {
            return null;
        }
        if (uri.Scheme == "http" && (uri.HostNameType != UriHostNameType.IPv4 || !IsDottedIpv4(uri.Host)))
            return null;
        return uri.GetLeftPart(UriPartial.Authority);
    }

    public static string? Origin(string? origin)
    {
        if (origin is null || origin.Any(char.IsWhiteSpace) || origin.Contains('\\') ||
            !Uri.TryCreate(origin, UriKind.Absolute, out var uri) ||
            uri.Scheme is not ("http" or "https") || uri.UserInfo != "" || uri.Query != "" ||
            uri.AbsolutePath != "/" || uri.Fragment != "") return null;
        return uri.GetLeftPart(UriPartial.Authority);
    }

    private static bool IsDottedIpv4(string value)
    {
        var parts = value.Split('.');
        return parts.Length == 4 && parts.All(p =>
            p.Length is > 0 and <= 3 && (p.Length == 1 || p[0] != '0') &&
            byte.TryParse(p, NumberStyles.None, CultureInfo.InvariantCulture, out _));
    }

    // Also lets a pending leave reach the host after the panel has closed.
    public static void Shutdown()
    {
        try { NativeCommand("""{"type":"shutdown"}"""u8.ToArray()); }
        catch (EntryPointNotFoundException) { }
    }
}
