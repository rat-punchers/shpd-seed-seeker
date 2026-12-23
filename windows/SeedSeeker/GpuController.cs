namespace SeedSeeker;

/// <summary>
/// The GPU side of the window: the saved switch, the engine calls behind it,
/// the status of the current or last search, and the one-time note.
///
/// Everything here belongs to the UI thread. The engine calls can block, so
/// they run on the thread pool, and their answers come back through the
/// caller's synchronization context. <see cref="Changed"/> says when to redraw.
/// </summary>
public sealed class GpuController
{
    /// <summary>How long a search must have been sped up before the note says so.</summary>
    internal static readonly TimeSpan NoteDelay = TimeSpan.FromSeconds(2);

    private readonly IGpuEngine engine;
    private readonly string path;
    private GpuPreference preference;
    private GpuInfo info = GpuInfo.Unknown;
    private GpuStatus status;
    private bool scanning;
    /// <summary>The search moved to a new session, whose "starting" is not news.</summary>
    private bool reopened;
    /// <summary>What the open session last said. A failed one repeats its failure until it closes, also after Try Again.</summary>
    private GpuStatus? polled;
    private TimeSpan? activeSince;
    /// <summary>The last mode call or retry; the next one waits for it, so the engine sees them in order.</summary>
    private Task engineCalls = Task.CompletedTask;
    /// <summary>Only the latest request may publish its info.</summary>
    private int infoRequest;

    public event Action? Changed;

    public GpuPresentation Presentation => GpuPresentation.Of(preference.Enabled, info, status, scanning);

    /// <summary>
    /// Whether the first-use note is showing. Separate from the saved "seen"
    /// flag, which is set the moment the note appears.
    /// </summary>
    public bool NoteVisible { get; private set; }

    /// <summary>
    /// Loads the preference from <paramref name="path"/> and configures the
    /// engine with it, keeping the engine's crash marker in the same directory.
    /// This does not touch the GPU; the first search or use of the switch does.
    /// </summary>
    public GpuController(IGpuEngine engine, string path)
    {
        this.engine = engine; this.path = path;
        preference = GpuPreference.Load(path);
        var directory = Path.GetDirectoryName(path);
        try { Directory.CreateDirectory(directory!); } catch { directory = null; }
        engine.Configure(directory, preference.Enabled);
    }

    /// <summary>The user moved the switch. The task ends once the engine has followed.</summary>
    public Task SetEnabled(bool enabled)
    {
        // An unavailable GPU shows its switch as off; that is not a choice.
        if (!Presentation.SwitchEnabled) return Task.CompletedTask;
        preference = new(enabled, IntroSeen: true); preference.Save(path);
        NoteVisible = false;
        CallInOrder(() => engine.SetMode(enabled));
        Changed?.Invoke();
        return LoadInfo();
    }

    /// <summary>Try Again: forgets the failure and asks the engine to probe once more.</summary>
    public Task Retry()
    {
        status = default; info = GpuInfo.Unknown;
        CallInOrder(engine.Retry);
        Changed?.Invoke();
        return LoadInfo();
    }

    /// <summary>A new search begins; it may still check saved seeds before it scans.</summary>
    public Task SearchStarted()
    {
        Reset();
        return info.State == GpuInfoState.Unknown ? LoadInfo() : Task.CompletedTask;
    }

    public void ScanStarted() { scanning = true; polled = null; Changed?.Invoke(); }

    /// <summary>The running search continues in a new session.</summary>
    public void ScanReopened() { reopened = true; polled = null; }

    /// <summary>The scan is over. Its status stays, now about the last search, and so does the note.</summary>
    public void ScanEnded() { scanning = false; reopened = false; activeSince = null; Changed?.Invoke(); }

    /// <summary>The results the status and the note were about are gone.</summary>
    public void Reset()
    {
        status = default; reopened = false; activeSince = null; NoteVisible = false;
        Changed?.Invoke();
    }

    public void DismissNote() { NoteVisible = false; Changed?.Invoke(); }

    /// <summary>
    /// Takes in one poll of the running session. <paramref name="read"/> is
    /// null when the status could not be read, which changes nothing.
    /// </summary>
    /// <param name="now">The search's own clock.</param>
    /// <param name="inFront">Whether the window is the active one.</param>
    public void Observe(GpuStatus? read, TimeSpan now, bool inFront)
    {
        var changed = read is { } next && Accept(next);
        if (preference.IntroSeen || !inFront || !Presentation.TagVisible) activeSince = null;
        else if (now - (activeSince ??= now) >= NoteDelay)
        {
            preference = preference with { IntroSeen = true }; preference.Save(path);
            NoteVisible = true; changed = true;
        }
        if (changed) Changed?.Invoke();
    }

    private bool Accept(GpuStatus next)
    {
        if (reopened && next.State == GpuState.Starting) return false;
        reopened = false;
        // Compared with what the session last said, not only with what is shown:
        // repeating a failure must not bring it back after Try Again.
        if (next == polled) return false;
        polled = next;
        if (next == status) return false;
        status = next;
        // A search that failed, or got past an earlier failure, has outdated
        // the answer the app holds; without a fresh one, clearing the results
        // would bring the old one back.
        if (Implied(next.State) is { } implied && implied != info.State) _ = LoadInfo();
        return true;
    }

    private static GpuInfoState? Implied(GpuState state) => state switch
    {
        GpuState.Active or GpuState.Idle => GpuInfoState.Ready,
        GpuState.Failed => GpuInfoState.Failed,
        GpuState.Unavailable => GpuInfoState.Unavailable,
        _ => null,
    };

    private void CallInOrder(Action call) =>
        engineCalls = engineCalls.ContinueWith(_ => call(), CancellationToken.None, TaskContinuationOptions.None, TaskScheduler.Default);

    /// <summary>
    /// Asks the engine about the GPU, after the mode calls already made: in
    /// mode off it would answer "unknown". It does not join their queue, so
    /// switching off can still interrupt a probe that takes seconds.
    /// </summary>
    private async Task LoadInfo()
    {
        var request = ++infoRequest;
        await engineCalls;
        if (request != infoRequest) return;
        var loaded = await Task.Run(engine.Info);
        // "Unknown" is no answer, so it never replaces one.
        if (request != infoRequest || loaded.State == GpuInfoState.Unknown) return;
        info = loaded; Changed?.Invoke();
    }
}
