using System.Text.Json;
using System.Text.Json.Serialization;

namespace SeedSeeker;

/// <summary>
/// Whether searches may use the graphics chip, and whether the user has seen
/// the note saying that one did.
///
/// Like <see cref="WorkerPreference"/> it describes this machine, not the
/// hunt: the GPU changes how fast seeds are found, never which, so nothing
/// that carries a query may pick it up. It has a file of its own because
/// saving the worker count rewrites <c>workers.json</c> whole.
///
/// Unset or unreadable means on, with the note still to come.
/// </summary>
public sealed record GpuPreference(bool Enabled = true, bool IntroSeen = false)
{
    /// <summary>The preference file's shape; an absent key means its default.</summary>
    private sealed class Stored
    {
        [JsonPropertyName("gpuAcceleration")] public bool? GpuAcceleration { get; set; }
        [JsonPropertyName("gpuIntroSeen")] public bool? GpuIntroSeen { get; set; }
    }

    public static GpuPreference Load(string path)
    {
        try
        {
            if (File.Exists(path) && JsonSerializer.Deserialize<Stored>(File.ReadAllText(path)) is { } saved)
                return new(saved.GpuAcceleration ?? true, saved.GpuIntroSeen ?? false);
        }
        catch { }
        return new();
    }

    /// <summary>An unwritable path is ignored, as for the worker count: the choice then lasts for this run.</summary>
    public void Save(string path)
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, JsonSerializer.Serialize(new Stored { GpuAcceleration = Enabled, GpuIntroSeen = IntroSeen }));
        }
        catch { }
    }
}
