# GPU benchmark and Java comparison

Measured on 2026-12-27. Rates are seeds searched per second.

| Query | Seed Seeker | Java | Seed Seeker / Java |
| --- | ---: | ---: | ---: |
| Four trinkets, on the GPU | 9,443,685,751 | 508,339 | about 18,600× |
| Four trinkets, on the CPU | 20,315,293 | 508,339 | 40× |
| +5 Crossbow, on the CPU | 53,737 | 1,499 | 35.8× |

The four-trinket query needs Dimensional Sundial, Rat Skull, Parchment Scrap and
Petrified Seed in the first four offers, grass on floor 4 and a dark garden on
floor 7. The GPU rejects almost every seed on trinkets and floor feelings, which
makes it close to a best case. The +5 Crossbow query cannot use the GPU.

**Machines**

- **GPU row:** RTX 5090 with a Ryzen 9 9950X (28 vCPUs).
- **Java and both CPU rows:** the same AMD EPYC machine with 16 vCPUs.

The GPU row therefore compares two machines. Java was not timed on the 9950X.
Seed Seeker's CPU searches ran 1.9 to 2.3 times faster there, so Java would
probably gain about as much, which would still leave the GPU roughly 8,000 times
faster.

## Seed Seeker on more machines

| Machine | Four trinkets, GPU | Four trinkets, CPU | +5 Crossbow, CPU |
| --- | ---: | ---: | ---: |
| RTX 5090, Ryzen 9 9950X (28 vCPUs) | 9.4 billion | 47.4 million | 104,065 |
| Apple M4 Pro (12 cores) | 489 million | 34.4 million | 37,962 |
| AMD EPYC (16 vCPUs) | no GPU | 20.3 million | 53,737 |

The Mac was running other work at the time, so its CPU rates are a little low.

## Method

- **Seed Seeker:** `tooling/benchmarks/quick.py`, the median of three runs of
  about 0.8 seconds, after checking a known answer. Rates leave out start-up.
- **Java:** `tooling/benchmarks/java_rate.py`, one process per vCPU. It speeds up
  for over a minute on the crossbow query, so the rate is its fastest 10 seconds
  of 160 (crossbow) or 100 (four trinkets), with the faster of two sets of JVM
  settings.

The [raw results](benchmarks/java-comparison/summary.json) include every Java
10-second rate. The older [matches-per-minute comparison](four-trinket-java-benchmark.md)
used an M4 Pro.
