namespace SeedSeeker;

/// <summary>
/// The live seeds-per-second figure. It is measured between changes of the
/// scanned count rather than between polls, because the count can stand still
/// for several polls and then jump, and smoothed so the figure stays readable.
/// </summary>
public sealed class SearchRate
{
    private long lastCount;
    private double lastChange;

    /// <summary>The smoothed rate, or zero before the first change.</summary>
    public double PerSecond { get; private set; }

    /// <param name="seconds">When the count was read, on the search's own clock.</param>
    public void Observe(long scanned, double seconds)
    {
        if (scanned <= lastCount || seconds <= lastChange) return;
        var sample = (scanned - lastCount) / (seconds - lastChange);
        PerSecond = PerSecond > 0 ? 0.7 * PerSecond + 0.3 * sample : sample;
        lastCount = scanned; lastChange = seconds;
    }

    /// <summary>The same search went on in a new session, whose count starts at zero.</summary>
    public void Reopen(double seconds) { lastCount = 0; lastChange = seconds; }

    /// <summary>A rate as "950", "4.6k", "291.0M" or "1.2B"; a dash when there is none.</summary>
    public static string Format(double perSecond) => perSecond switch
    {
        not > 0 or double.PositiveInfinity => "—",
        // Each unit starts where the one below would round up to 1000.
        >= 999_950_000 => $"{perSecond / 1e9:0.0}B",
        >= 999_950 => $"{perSecond / 1e6:0.0}M",
        >= 999.5 => $"{perSecond / 1e3:0.0}k",
        _ => $"{perSecond:0}",
    };
}
