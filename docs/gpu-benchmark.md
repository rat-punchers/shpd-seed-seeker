# GPU benchmark and Java comparison

CPU rows re-measured on 2027-01-01; RTX 5090 GPU and Java rows are from
2026-12-27 (neither the GPU shader nor the Shattered Pixel Dungeon v4.0.4 JAR
changed). Rates are seeds searched per second.

| Query | Seed Seeker | Java | Seed Seeker / Java |
| --- | ---: | ---: | ---: |
| Four trinkets, on the GPU | 9,443,685,751 | 508,339 | about 18,600× |
| Four trinkets, on the CPU | 1,028,766,891 | 508,339 | about 2,020× |
| +5 Crossbow, on the CPU | 94,784 | 1,499 | 63.2× |

The four-trinket query needs Dimensional Sundial, Rat Skull, Parchment Scrap and
Petrified Seed in the first four offers, grass on floor 4 and a dark garden on
floor 7. Both the GPU screener and the CPU trinket preflight reject almost every
seed on trinkets and floor feelings, which makes it close to a best case. The
+5 Crossbow query cannot use the GPU.

**Machines**

- **GPU row:** RTX 5090 with a Ryzen 9 9950X (28 vCPUs), measured 2026-12-27.
- **Java and both CPU rows:** an AMD EPYC machine with 16 vCPUs (Java measured
  2026-12-27; Seed Seeker CPU re-measured 2027-01-01).

The GPU row therefore compares two machines. Java was not timed on the 9950X.
On the 2026-12-27 build, Seed Seeker's CPU searches ran 1.9 to 2.3 times faster
on the 28-vCPU 9950X than on the 16-vCPU EPYC, so Java would probably gain
about as much, which would still leave the GPU roughly 8,000 times faster.

## Seed Seeker on more machines

| Machine | Measured | Four trinkets, GPU | Four trinkets, CPU | +5 Crossbow, CPU |
| --- | --- | ---: | ---: | ---: |
| RTX 5090, Ryzen 9 9950X (28 vCPUs) | 2026-12-27 | 9.4 billion | 47.4 million | 104,065 |
| Apple M4 Pro (12 cores) | 2027-01-01 | 454 million | 609 million | 59,560 |
| AMD EPYC (16 vCPUs) | 2027-01-01 | no GPU | 1.03 billion | 94,784 |

The Mac was running other work at the time (load 5.2), so its rates are a
little low; on the 2027-01-01 build its CPU trinket preflight still outpaces
its integrated Metal GPU.

## Method

- **Seed Seeker:** `tooling/benchmarks/quick.py`, the median of three runs of
  about 0.8 seconds, after checking a known answer. Rates leave out start-up.
  On the 16-vCPU AMD EPYC, separate 10-second steady-state runs matched within
  0.5% (1,025,746,230 seeds/s on Four trinkets CPU; 95,183 seeds/s on +5
  Crossbow CPU).
- **Java:** `tooling/benchmarks/java_rate.py`, one process per vCPU. It speeds up
  for over a minute on the crossbow query, so the rate is its fastest 10 seconds
  of 160 (crossbow) or 100 (four trinkets), with the faster of two sets of JVM
  settings.

The [raw results](benchmarks/java-comparison/summary.json) include every Java
10-second rate. The older [matches-per-minute comparison](four-trinket-java-benchmark.md)
used an M4 Pro.
