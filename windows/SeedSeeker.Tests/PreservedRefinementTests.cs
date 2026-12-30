using Xunit;

namespace SeedSeeker.Tests;

public sealed class PreservedRefinementTests
{
    [Fact]
    public void FilteringReappliesTheOriginalTrinket()
    {
        var baseline = ResultsExport.DecodeQueryDocument("""
            {"auto_apply_trinket":true,"max_depth":19,"requirements":[
              {"kind":"weapon","effect":"Grim"}]}
            """);
        var narrowed = ResultsExport.DecodeQueryDocument("""
            {"auto_apply_trinket":true,"max_depth":19,"requirements":[
              {"kind":"weapon","effect":"Grim"},
              {"item":"whip","effect":"Venomous"}]}
            """);
        const string seed = "EYY-RUL-LQG";
        var engine = new NativeEngine();
        Assert.Null(Assert.Single(engine.FilterRecipes(baseline, baseline, [new(seed, 1)])).SelectedTrinket);
        Assert.Equal("parchment_scrap", Assert.Single(engine.FilterRecipes(narrowed, baseline, [new(seed, 1)])).SelectedTrinket);
    }

    [Fact]
    public async Task ResumeKeepsARediscoveredGrimRecipeWithoutReplacingTheOriginalRingSource()
    {
        const string seed = "SRU-YSU-QHS";
        var ring = ResultsExport.DecodeQueryDocument("""{"max_depth":19,"requirements":[{"kind":"ring"}]}""");
        var grim = ResultsExport.DecodeQueryDocument("""
            {"max_depth":19,"auto_apply_trinket":true,"requirements":[{"kind":"weapon","effect":"Grim"}]}
            """);
        var engine = new NativeEngine();
        var original = Assert.Single(engine.FilterRecipes(ring, ring, [new(seed, 1)]));
        Assert.Null(original.SelectedTrinket);
        var pool = TargetRun.Remember(null, ring, [original]);
        var rejected = engine.FilterRecipes(grim, ring, [original]);
        Assert.Empty(rejected);

        // Local and helper matches reach Find via the same PollRecipes call.
        var value = checked((long)SeedCode.Value(seed));
        using var run = new ClusterController().BeginFind();
        var session = Assert.IsType<NativeSearch>(await run.OpenAsync(grim, 1, (value, 1)));
        Assert.True(SpinWait.SpinUntil(() => session.Status().Scanned == 1, TimeSpan.FromSeconds(5)));
        run.Cancel(); // The queued recipe still belongs to the confirmed prefix.
        var confirmed = new Dictionary<string, SeedResult>();
        Assert.True(SpinWait.SpinUntil(() =>
        {
            foreach (var recipe in session.PollRecipes(1)) confirmed.Add(recipe.Seed, recipe);
            return session.Status().State != SearchState.Running;
        }, TimeSpan.FromSeconds(5)));
        Assert.Equal(SearchState.Cancelled, session.Status().State);
        Assert.Equal("parchment_scrap", confirmed[seed].SelectedTrinket);
        var cursor = session.ResumeHint();
        Assert.Equal(value + 1, cursor.ResumeFrom);
        var checkpoint = new BaseRun(grim, cursor.ResumeFrom, cursor.Remaining, confirmed);
        pool = TargetRun.Remember(pool, grim, confirmed.Values);

        var resumed = Assert.IsType<BaseRun>(checkpoint.ForQuery(grim.Clone()));
        var restored = resumed.RestoreRejected(engine, [seed], rejected);
        Assert.Equal(confirmed[seed], Assert.Single(restored));
        Assert.Null(checkpoint.ForQuery(ring));
        Assert.Equal(original, pool.Recipes![seed]);
        Assert.Equal(ResultsExport.EncodeQueryDocument(ring), ResultsExport.EncodeQueryDocument(pool.Sources![seed]));
    }
}
