# Single-core search performance

We measured the CPU-only CLI against commit `c10c2b8c3f3ca4b2733dacfc6de1dddc734bea68`.
The two release columns use the same compiler settings on each machine. The
third build adds local CPU tuning and profile-guided optimization (PGO).
Both gain columns use the original release as their baseline.

Full-depth throughput rose **33.2% on Memo** and **45.7% on Baghdad**
with the standard release. CPU tuning and PGO took Baghdad to **56.4%**.
Neither host reached the goal of doubling raw generation. The standard
release cleared 50% more matches/s for both +5 weapons and the broad +3
weapon search on both hosts. Blade and Might gained 38.8% on Memo and
47.1% on Baghdad. The tuned Baghdad build reached 56.4% on that search
and 100.4% on the +3 weapon search.

Use the standard release on Memo for full-depth work. The tuned build was
slightly slower there. It helped most on trinket searches on both machines
and beat the standard release across all eight searches on Baghdad.

## How to read the results

The full-depth control searches for any +2 weapon from a heap through
depth 19. This requires every seed to generate all 16 regular floors.
The filter has no early room, quest, vault, identity deck or trinket
rejection. This measures full generation with the CLI's usual matching and
result handling. The other seven searches include their normal preflight
shortcuts, so a faster search can reflect fewer floors generated per seed.

Each rate is the median of three runs over the same range from `AAA-AAA-AAA`.
The order rotates through baseline, release and tuned in three rounds. The
CLI measures the search. The harness checks workers, seed count and exact
match count on every run. The same matches per fixed range make the relative
gains in seeds/s and matches/s identical. Two matches in the Blade and Might
range give a particularly imprecise estimate of the frequency on other ranges.

Memo ran rustc 1.101.0 on macOS with one search worker, scheduled by the OS.
Baghdad ran rustc 1.99.0 on Linux with AVX2, pinned to logical CPU 4.
No run used the GPU. Training also used one search worker. The six training
queries differ from all the timed queries and start at the same seed.

The first Memo Blade and Might comparison had a large slowdown during
one tuned run. We repeated all three builds for any search with a slowest
time more than 15% above the fastest for the same build. Only this search
met the criterion. The tables use the full repeat regardless of outcome.
The [initial timings](memo-first-blade.json) are included for comparison.

### Memo · Apple M4 Pro

| Query | Seeds | Matches | Baseline seeds/s | Release seeds/s | Release gain | Tuned seeds/s | Tuned gain |
|:--|--:|--:|--:|--:|--:|--:|--:|
| Full depth 19 | 5,000 | 1,500 | 1,334 | 1,777 | +33.2% | 1,735 | +30.1% |
| Runic Blade + Ring of Might | 20,000 | 2 | 1,345 | 1,867 | +38.8% | 1,861 | +38.4% |
| +5 Crossbow | 12,000 | 293 | 4,549 | 7,371 | +62.0% | 7,398 | +62.6% |
| +5 Runic Blade (CLI default) | 12,000 | 297 | 4,580 | 7,524 | +64.3% | 7,538 | +64.6% |
| Weapon +3 | 5,000 | 440 | 2,998 | 5,165 | +72.3% | 5,258 | +75.4% |
| Statue weapon +2 | 5,000 | 167 | 2,948 | 9,434 | +220.0% | 9,452 | +220.6% |
| Vault Thorns plate +3 | 20,000 | 422 | 15,083 | 43,478 | +188.3% | 43,573 | +188.9% |
| Four trinkets | 20,000,000 | 9 | 6,393,862 | 54,794,521 | +757.0% | 64,935,065 | +915.6% |

### Baghdad · Intel(R) Core(TM) i5-10400F CPU @ 2.90GHz

| Query | Seeds | Matches | Baseline seeds/s | Release seeds/s | Release gain | Tuned seeds/s | Tuned gain |
|:--|--:|--:|--:|--:|--:|--:|--:|
| Full depth 19 | 5,000 | 1,500 | 587 | 855 | +45.7% | 918 | +56.4% |
| Runic Blade + Ring of Might | 20,000 | 2 | 597 | 878 | +47.1% | 934 | +56.4% |
| +5 Crossbow | 12,000 | 293 | 1,984 | 3,578 | +80.3% | 3,800 | +91.5% |
| +5 Runic Blade (CLI default) | 12,000 | 297 | 2,027 | 3,611 | +78.2% | 3,855 | +90.2% |
| Weapon +3 | 5,000 | 440 | 1,281 | 2,418 | +88.7% | 2,568 | +100.4% |
| Statue weapon +2 | 5,000 | 167 | 1,298 | 4,440 | +242.2% | 4,613 | +255.4% |
| Vault Thorns plate +3 | 20,000 | 422 | 7,692 | 23,310 | +203.0% | 24,125 | +213.6% |
| Four trinkets | 20,000,000 | 9 | 4,033,071 | 22,271,715 | +452.2% | 27,285,130 | +576.5% |

### Matches per second

| Query | Memo baseline | Memo release | Memo tuned | Baghdad baseline | Baghdad release | Baghdad tuned |
|:--|--:|--:|--:|--:|--:|--:|
| Full depth 19 | 400.107 | 533.049 | 520.472 | 176.036 | 256.498 | 275.280 |
| Runic Blade + Ring of Might | 0.134 | 0.187 | 0.186 | 0.060 | 0.088 | 0.093 |
| +5 Crossbow | 111.069 | 179.975 | 180.641 | 48.454 | 87.358 | 92.780 |
| +5 Runic Blade (CLI default) | 113.359 | 186.207 | 186.558 | 50.169 | 89.377 | 95.406 |
| Weapon +3 | 263.789 | 454.545 | 462.671 | 112.763 | 212.766 | 225.989 |
| Statue weapon +2 | 98.467 | 315.094 | 315.690 | 43.343 | 148.313 | 154.059 |
| Vault Thorns plate +3 | 318.250 | 917.391 | 919.390 | 162.308 | 491.841 | 509.047 |
| Four trinkets | 2.877 | 24.658 | 29.221 | 1.815 | 10.022 | 12.278 |

The raw elapsed times in seconds and the derived rates are in
[memo.json](memo.json) and [baghdad.json](baghdad.json).

## What changes the cost

- The Imp can roll different rewards when the next artifact is the Unstable
  Spellbook or the artifact deck is exhausted. The search checks whether
  these branches matter for a required reward. Only then does it replay
  selected shops and prize rooms, starting at their own floor seeds. This
  narrows the possible number of artifact draws before the Imp.
- A bonus room can be present without containing a +3 prize. A partial
  floor run can check the room's drops before generating terrain, mobs and
  ordinary items. The check keeps separate opportunities from quests and
  the vault. When prior deck contents could change floor randomness, the
  engine keeps the original upper bound.
- An ordinary Blade and Might search can match through common drops and
  mimics until late in the run. Most floors still need spatial generation.
  Compact collision scans, cached draw-free placement results, packed
  terrain masks and lazy entrance visibility reduce that cost. The RNG
  batches independent draws while preserving Java's exact final state.
- The trinket preflight can reject a seed before run initialization.
  It checks for possible redraws before jumping to the private deck and
  replays the full initializer when the jump is uncertain.

The planner also admits Grassy Grave tomb prizes, including the Shocking
Kunai on floor 18 of `AAA-AAA-AAB`. The quest checks account for repeated
rings and wands within one deck and across a reset. These corrections have
dedicated regression tests outside the timing windows.

## Verification

All three builds on both hosts produced the same match count on every
timed range. Counts alone cannot verify individual match identities.
A separate pass compared each CLI scout report for 1,024 dispersed seeds
through floor 24. It covers item identity, upgrade, effect, source,
accessibility and artifact order. It does not expose every terrain cell or
RNG state. The Rust tests also compare optimized routines to scalar paths
and check the isolated room bounds against full generation.

The scout reports matched byte for byte. Their concatenated SHA-256 was
`53efff7495b19e4b09ec4398e7cf2fa7951a098428fc7e6521667445b1006fc6`.

## Reproduce

From the repository root, use the [benchmark](../../../tooling/benchmarks/one_core.py)
and the optional [local PGO build](../../../tooling/benchmarks/build-one-core.sh).
The latter needs `rustup component add llvm-tools` and builds for the current
CPU. Keep its binary on a compatible machine. It stores the merged profile
and binary under the ignored target directory. It leaves shipping profiles
and release settings unchanged.

```sh
export CARGO_BUILD_JOBS=4 RAYON_NUM_THREADS=4
work="$(mktemp -d)"
git archive c10c2b8c3f3ca4b2733dacfc6de1dddc734bea68 | tar -xf - -C "$work"
(cd "$work" && cargo build --locked --release -p shpd-seedfinder-cli --no-default-features --bin seed-seeker)
cargo build --locked --release -p shpd-seedfinder-cli --no-default-features --bin seed-seeker
# On Baghdad, use TRAIN_CPU=4 for this command.
bash tooling/benchmarks/build-one-core.sh

# Keep the host free of concurrent builds and searches.
# On Baghdad, prefix the python3 command with taskset -c 4.
run_comparison() {
  python3 -B tooling/benchmarks/one_core.py \
    --before "$work/target/release/seed-seeker" \
    --after target/release/seed-seeker \
    --pgo target/one-core/pgo/seed-seeker "$@"
}
run_comparison --runs 3 --json "$work/results.json"
run_comparison --scout-only
```

To measure portable releases alone, omit the PGO build and `--pgo` argument.
The harness then alternates which release runs first in each pair.
