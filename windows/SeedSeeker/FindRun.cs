// SPDX-License-Identifier: GPL-3.0-or-later
namespace SeedSeeker;

/// <summary>One click on Start Search, including verification and every native
/// session needed to reach the result limit. Cancellation survives each handle.</summary>
internal sealed class FindRun : IDisposable
{
    private readonly ClusterController controller;
    private readonly string? origin;
    private volatile bool cancelled;
    public bool Cancelled => cancelled;
    public bool Distributed { get; }
    public NativeSearch? Session { get; private set; }

    internal FindRun(ClusterController controller)
    {
        this.controller = controller;
        Distributed = controller.Status.Active;
        origin = controller.Status.Origin;
    }

    internal bool Matches(ControllerSnapshot status) => Distributed == status.Active &&
        (!Distributed || origin == status.Origin);

    public void Cancel()
    {
        if (cancelled) return;
        cancelled = true;
        Session?.Cancel();
    }

    public double Rate(double standalone)
    {
        if (!Distributed) return standalone;
        var status = controller.Status;
        if (Cancelled || !status.Active || !status.Searching || status.Waiting) return 0;
        return status.Local || status.Peers.Any(peer => peer.Enabled && peer.Online) ? status.Rate : 0;
    }

    public bool NeedsMore(SearchStatus status, long remaining, int collected, int goal) =>
        !Cancelled && status.State == SearchState.Completed && status.Scanned > 0 && remaining > 0 && collected < goal;

    public Task<NativeSearch?> OpenAsync(QuerySettings query, int workers, (long ResumeFrom, long Remaining)? window) =>
        OpenAsync(() => NativeEngine.EncodeQuery(query), packet => NativeEngine.StartSession(packet, workers, window));

    // The engine chooses the route at start. Recheck after query encoding on
    // the worker, then check again before publishing a newly returned handle.
    internal async Task<NativeSearch?> OpenAsync(Func<byte[]> prepare, Func<byte[], NativeSearch> start)
    {
        if (Cancelled) return null;
        NativeSearch? next;
        try
        {
            next = await Task.Run(() =>
            {
                if (Cancelled) return null;
                var packet = prepare();
                if (!CanStart()) return null;
                var opened = start(packet);
                // A takeover can land inside the native call. Stop a mismatched
                // handle here, without waiting for the UI thread to run again.
                if (!Cancelled && (!Distributed || CanStart())) return opened;
                opened.Cancel();
                opened.Dispose();
                return null;
            });
        }
        catch (InvalidOperationException)
        {
            controller.Poll();
            if (!Cancelled) throw;
            return null;
        }

        controller.Poll();
        if (next is null || Cancelled)
        {
            next?.Cancel();
            next?.Dispose();
            Cancel();
            return null;
        }
        Session?.Dispose();
        return Session = next;
    }

    private bool CanStart() => controller.ReadStatus() is { } status && Matches(status) && !Cancelled;

    public void Dispose()
    {
        cancelled = true;
        Session?.Dispose();
        controller.EndFind(this);
    }
}

/// <summary>Keep the recipes confirmed by this traversal with its cursor.
/// TargetRun still owns each seed's original source for future refinements.</summary>
internal sealed record BaseRun(QuerySettings Query, long ResumeFrom, long Remaining,
    IReadOnlyDictionary<string, SeedResult> Confirmed)
{
    public BaseRun? ForQuery(QuerySettings query) =>
        ResultsExport.EncodeQueryDocument(Query) == ResultsExport.EncodeQueryDocument(query) ? this : null;

    public IReadOnlyList<SeedResult> RestoreRejected(NativeEngine engine, string[] seeds, IReadOnlyList<SeedResult> survivors)
    {
        if (survivors.Count == seeds.Length) return survivors;
        // A scan can rediscover an earlier rejection with a different recipe.
        // Its seed may now be behind the cursor. Only retry those misses, using
        // the query that confirmed them, and keep the original batch order.
        var kept = survivors.ToDictionary(recipe => recipe.Seed);
        var retry = seeds.Where(seed => !kept.ContainsKey(seed) && Confirmed.ContainsKey(seed))
            .Select(seed => Confirmed[seed]).ToArray();
        if (retry.Length == 0) return survivors;
        foreach (var match in engine.FilterRecipes(Query, Query, retry)) kept[match.Seed] = match;
        return seeds.Where(kept.ContainsKey).Select(seed => kept[seed]).ToArray();
    }
}
