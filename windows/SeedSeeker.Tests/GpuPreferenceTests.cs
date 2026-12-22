using System.Collections.ObjectModel;
using System.Text.Json;
using System.Text.Json.Nodes;
using Xunit;

namespace SeedSeeker.Tests;

/// <summary>
/// The GPU switch and its "note seen" flag: on until the user says otherwise,
/// kept apart from the worker count, and never part of anything that carries a
/// query.
/// </summary>
public sealed class GpuPreferenceTests : IDisposable
{
    private readonly string directory =
        Path.Combine(Path.GetTempPath(), $"seedseeker-gpu-{Guid.NewGuid():N}");

    private string At(string name = "gpu.json") => Path.Combine(directory, name);

    public void Dispose() { try { Directory.Delete(directory, recursive: true); } catch { } }

    [Theory]
    [InlineData(null)]
    [InlineData("{}")]
    [InlineData("null")]
    [InlineData("not json at all")]
    [InlineData("""{ "gpuAcceleration": "yes" }""")]
    public void AnUnsetOrUnreadablePreferenceMeansOnWithTheNoteStillToCome(string? contents)
    {
        Directory.CreateDirectory(directory);
        if (contents is not null) File.WriteAllText(At(), contents);
        Assert.Equal(new GpuPreference(Enabled: true, IntroSeen: false), GpuPreference.Load(At()));
    }

    [Theory]
    [InlineData("""{ "gpuAcceleration": false }""", false, false)]
    [InlineData("""{ "gpuIntroSeen": true }""", true, true)]
    public void AnAbsentKeyKeepsItsOwnDefault(string contents, bool enabled, bool introSeen)
    {
        Directory.CreateDirectory(directory);
        File.WriteAllText(At(), contents);
        Assert.Equal(new GpuPreference(enabled, introSeen), GpuPreference.Load(At()));
    }

    [Theory]
    [InlineData(true, false)]
    [InlineData(false, true)]
    [InlineData(true, true)]
    [InlineData(false, false)]
    public void ASavedPreferenceComesBack(bool enabled, bool introSeen)
    {
        // The directory does not exist yet, as on a first launch.
        new GpuPreference(enabled, introSeen).Save(At());
        Assert.Equal(new GpuPreference(enabled, introSeen), GpuPreference.Load(At()));
        var stored = JsonNode.Parse(File.ReadAllText(At()))!.AsObject();
        Assert.Equal(["gpuAcceleration", "gpuIntroSeen"], stored.Select(entry => entry.Key));
    }

    [Fact]
    public void SavingSurvivesAnUnwritablePath()
    {
        Directory.CreateDirectory(directory);
        File.WriteAllText(At("file.json"), "{}");
        var blocked = Path.Combine(At("file.json"), "nested", "gpu.json");
        new GpuPreference(Enabled: false).Save(blocked);
        Assert.Equal(new GpuPreference(), GpuPreference.Load(blocked));
    }

    /// <summary>
    /// Saving the worker count rewrites its whole file, which is why the GPU
    /// switch has another: neither save may cost the other its value.
    /// </summary>
    [Fact]
    public void TheWorkerCountAndTheGpuSwitchDoNotOverwriteEachOther()
    {
        new GpuPreference(Enabled: false, IntroSeen: true).Save(At());
        WorkerPreference.Save(At("workers.json"), 3, 8);
        new GpuPreference(Enabled: false, IntroSeen: true).Save(At());
        Assert.Equal(new GpuPreference(Enabled: false, IntroSeen: true), GpuPreference.Load(At()));
        Assert.Equal(3, WorkerPreference.Load(At("workers.json"), 8));
        Assert.DoesNotContain("gpu", File.ReadAllText(At("workers.json")), StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>
    /// Two runs that differ only in the GPU switch find the same seeds, so
    /// nothing that carries a query mentions it: the query document, copied
    /// searches, results files, share links, query.json and presets.
    /// </summary>
    [Fact]
    public void ThePreferenceNeverEntersAQueryDocumentExportPresetOrLink()
    {
        var query = new QuerySettings
        {
            Requirements = new ObservableCollection<ItemRequirement>([
                new() { Kind = ItemKind.Ring, Upgrade = 3, UpgradeMatch = UpgradeMatch.AtLeast }]),
            MaximumDepth = 12,
            RequireBlacksmith = true,
        };
        var document = ResultsExport.EncodeQueryDocument(query);
        // A link is packed, so it is what it decodes to that has to be clean.
        var link = NativeEngine.TryEncodeShareLink(document);
        Assert.NotNull(link);
        string?[] carriers = [
            document,
            ResultsExport.EncodeCopiedQuery(query),
            ResultsExport.Encode(query, ["AAA-AAA-BUH"], "1.0.0"),
            NativeEngine.TryDecodeShareText(link),
            JsonSerializer.Serialize(query),
            JsonSerializer.Serialize(new QueryPreset { Name = "p", Query = query }),
        ];
        Assert.All(carriers, carrier =>
        {
            Assert.NotNull(carrier);
            Assert.DoesNotContain("gpu", carrier, StringComparison.OrdinalIgnoreCase);
            Assert.DoesNotContain("acceleration", carrier, StringComparison.OrdinalIgnoreCase);
        });
        Assert.DoesNotContain(typeof(QuerySettings).GetProperties(),
            property => property.Name.Contains("Gpu", StringComparison.OrdinalIgnoreCase));
    }
}
