# GPU acceleration: best case

These are the highest rates we have recorded with GPU acceleration on. They come
from runs made on 2026-12-22 and 2026-12-23 while the feature was being built;
nothing was re-run for this page.

The GPU rejects seeds that cannot match on trinkets, early items, floor
feelings, quests or the Imp Vault. The CPU then generates and checks the seeds
that are left. A query that rejects almost everything on the GPU is the best
case. A query the GPU cannot screen, such as a single weapon through floor 19,
runs on the CPU at its usual speed.

## Highest rate per device

| Device | Query | Seeds | Matches | Seeds/second |
| --- | --- | ---: | ---: | ---: |
| Apple M4 Pro (Metal) | Rare early items, below | 60,000,000 | 0 | **364 million** |
| Apple M4 Pro (Metal) | Trinket, early item and floor feelings | 8,388,608 | 123 | 291.3 million |
| GeForce GTX 1660 SUPER, i5-10400F (Vulkan) | Trinket, early item and floor feelings | 8,388,608 | 123 | 90.1 million |
| Galaxy S10, Adreno 640 (Vulkan) | Trinket, early item and floor feelings | 524,288 | 34 | 2.6 million |

The first row is the median of 12 runs of the final code (0.165 s, range
0.164–0.180 s). The other rows were measured on earlier builds of the feature
([#238](https://github.com/rat-punchers/shpd-seed-seeker/pull/238),
[#240](https://github.com/rat-punchers/shpd-seed-seeker/pull/240)).

Rates cover the search itself and leave out GPU start-up. Short searches gain
less for that reason.

## Against the same device's CPU

Same query and same matches, with the GPU on and off. This query also screens
the Imp Vault, which costs the CPU the most.

| Device | CPU threads | GPU speedup |
| --- | ---: | ---: |
| Apple M4 Pro | 12 | 6.4× |
| GeForce GTX 1660 SUPER, i5-10400F | 12 | 7.6× |
| Galaxy S10 | 8 | 10.5× |

There is no Java figure here: the queries in the
[Java comparison](../README.md#benchmarks) have not been timed with the GPU on.

## Reproduce the top result

Save this as `query.json`:

```json
{
  "max_depth": 4,
  "floor_requirements": [
    { "depth": 2, "feeling": "secrets" },
    { "depth": 3, "feeling": "secrets" },
    { "depth": 4, "feeling": "secrets" }
  ],
  "requirements": [
    { "item": "mimic_tooth", "select_trinket": true },
    { "item": "ring_haste", "max_depth": 1 },
    { "item": "ethereal_chains", "max_depth": 1 }
  ]
}
```

```sh
cargo run --release -p shpd-seedfinder-cli -- -i query.json -b 60000000 --gpu on
```
