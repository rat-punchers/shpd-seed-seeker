// SPDX-License-Identifier: GPL-3.0-or-later
using System.Text.Json;

namespace SeedSeeker;

/// <summary>Both roles use the same nonblocking JSON entry point.</summary>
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

    // Only the origin belongs in UI, even if the pasted link is malformed.
    // Rust checks token length and enforces network restrictions before use.
    public static string? Destination(string link, string marker)
    {
        var index = link.IndexOf(marker, StringComparison.Ordinal);
        if (index < 1 || link[index - 1] == '/' || link.Length > 4096 || index + marker.Length == link.Length ||
            !link[(index + marker.Length)..].All(c => char.IsAsciiLetterOrDigit(c) || c is '-' or '_')) return null;
        return Origin(link[..index]);
    }

    public static string? Origin(string? origin)
    {
        if (origin is null || origin.Any(char.IsWhiteSpace) || origin.Contains('\\') ||
            !Uri.TryCreate(origin, UriKind.Absolute, out var uri) ||
            uri.Scheme is not ("http" or "https") || uri.UserInfo != "" || uri.Query != "" ||
            uri.AbsolutePath != "/" || uri.Fragment != "") return null;
        return uri.GetLeftPart(UriPartial.Authority);
    }

    // Also lets a pending leave reach the host after the panel has closed.
    public static void Shutdown()
    {
        try { NativeCommand("""{"type":"shutdown"}"""u8.ToArray()); }
        catch (EntryPointNotFoundException) { }
    }
}
