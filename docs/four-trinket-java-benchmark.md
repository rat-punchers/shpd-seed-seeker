# Four-trinket search versus Java

Measured on 2026-12-20 on a 12-core Apple M4 Pro macOS arm64 host. Seed Seeker
used a macOS arm64 release build with fresh query-specific PGO; Java used the
pinned Shattered Pixel Dungeon v4.0.4 desktop JAR and OpenJDK 27.0.1.1. Each
side ran twelve workers for two warmed, timed minutes. One mode occupied the
CPU at a time, with mode order reversed on successive blocks. Timings include
batch protocol overhead. Both searched dispersed numeric seeds from the
benchmark's fixed seed formula, starting at index 1,000,000.

The attached query requires all four initial catalyst offers: Dimensional
Sundial, Rat Skull, Parchment Scrap, and Petrified Seed. At the user's request,
the dark garden or secret garden condition moved from depth 17 to depth 7, and
depth 4 must have the GRASS feeling to keep result counts below 1,024. The
query retains `max_depth: 22`, `auto_apply_trinket: true`, and
`exclude_blacksmith_rewards: true`. Explicit trinket requirements disable
automatic trinket selection, and the last required floor is depth 7.

| Engine | Timed seeds | Matches | Seeds/second | Matches/minute |
| --- | ---: | ---: | ---: | ---: |
| Java game JAR | 25,857,024 | 8 | 215,455 | 4.00 |
| Seed Seeker (arm64 PGO) | 1,169,817,600 | 390 | 9,747,782 | 194.99 |

Seed Seeker searched **45.2×** as many seeds per second and observed **48.8×**
as many matches per minute. The latter ratio is less precise because Java found
only 8 matches. A simple independent rare-event approximation gives a 95%
interval of about 25–114× for the observed match-rate ratio; it does not include
host-load or implementation uncertainty. The two samples' match densities were
0.309 and 0.333 per million seeds, respectively.

The Java adapter checks the four initial offers before generating floors, so
both engines avoid floor generation for seeds whose offers cannot match. It
checks GRASS at depth 4, then DARK and the presence of either garden room at
depth 7. Three known positive seeds were checked against both engines before
timing. At the user's request, **equivalence tests and post-run replays were
skipped** for this benchmark. Thus these timings do not establish full
Java/native match-set parity.

Reproduce with:

```sh
tooling/benchmarks/run-four-trinkets.sh --minutes 2 --workers 12 \
  --output target/benchmark/m4-four-trinkets-v404
```

The [machine-readable summary](benchmarks/four-trinket-garden/summary.json) is
committed. The run's raw blocks, environment, source hashes, binary hash, and
profile hash are under `target/benchmark/m4-four-trinkets-v404/`
(ignored by Git). The official JAR SHA-256 was
`1e98d7d7b15034c1853f83a177bb92fb2244810686fbfb259cc2f1197e0a8d7f`.
