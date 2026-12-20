# Exact item and cell equivalence

The [v4.0.4 report](v4.0.4-1024.json) covers seeds 0 through 1,023 against
the official desktop JAR, build 937. All 1,024 matched. The run compared
101,191 item records, 76,116 physical item locations and 41,311,652 terrain
cells across 21,504 maps. This sample covers fresh Warrior runs with no
challenges or equipped trinket. [Separate fixtures](../oracle-4.0/README.md)
cover other profiles and the Blacksmith mines.

## Coverage

This harness generates every supported floor through 24 and the Imp vault for
consecutive seeds with zero challenges and a Warrior. It compares sorted
multisets of `(floor, source, item, upgrade, cursed, effect)` without hashes or
search early exits. Duplicate entries count separately. All catalog weapons,
armor, rings, wands, and artifacts are included, including quest choices, shops, mimics,
and statues, plus the four initial catalyst offers. A separate sorted multiset
compares `(floor, branch, cell, item, upgrade, cursed, effect)` for physical
equipment and artifacts in heaps, shops, mimics, and statues. Quest reward choices and the
unplaced floor-20 shop cache have no physical cell in this profile.

For all 20 regular floors and the vault, every integer terrain cell is compared
directly, along with width and height. No map hashes substitute for cell equality.
The production world generator supplies the item multiset; the regional floor
generators expose the terrain and placement event records used by the cell check.
Consumables, quantities, mob identities, custom visual tiles, secret flags,
accessibility groups and boss terrain are outside this comparison. Separate
tests compare the supported boss maps on floors 5 and 15.

The batch oracle uses the [fixture oracle](../oracle-4.0/README.md) to verify
the JAR and initialize the game headlessly. Only the existing `TextureFilm`
and `ItemSprite` stand-ins replace game classes. Each seed resets the game
and the Imp's persistent reward fields. Boss floors 5, 10, and 15 contribute
no catalog equipment or persistent item-deck changes and are skipped. The
comparison includes the floor 20 shop and generates the vault after the main
dungeon. The Imp's artifacts use the transfer amount (+5) for search records
and internal levels for physical cells.

The [v4.0.0 report](v4.0.0-10000.json) and [prerelease report](prerelease-100000.json)
document the JARs, sample sizes and scope of those earlier runs.

## Run

From the repository root, build the Rust comparator and run one shard. The
runner downloads and verifies the current JAR through `tooling/oracle-4.0/run.sh`
and compiles the batch oracle with the selected JDK.

```sh
cargo build --release -j 2 -p shpd-seedfinder-core --example equivalence
python3 tooling/parity/run_equivalence.py 1024 1 \
  --output tooling/oracle-4.0/.work/equivalence-new \
  --exe target/release/examples/equivalence
```

On Windows use the `.exe` suffix and the GNU Rust toolchain if MSVC is absent.
Set `JAVA_21_HOME`, `JAVA_HOME`, or pass `--java` with the Java executable.
The v4.0.4 validation used Eclipse Adoptium JDK 21.0.13.1 on macOS arm64.
The output directory must not exist. The runner freezes the comparator binary
and records its hash, the Git revision, oracle hash, and exact seed coverage.

Each shard retains compressed oracle records, JSON multiset differences,
stderr, and a completion record. `progress.json` is partial progress only.
A successful result requires every shard to finish, each comparator summary
to report the requested count with zero deviations and errors, and all process
exit codes to be zero. The comparator rejects missing or out-of-order seeds.
Generating full dungeons is much slower than the finder search benchmark;
measure sustained throughput before estimating a multi-million-seed run.

## Recheck a fix without regenerating the oracle

```sh
python3 tooling/parity/replay_equivalence.py \
  tooling/oracle-4.0/.work/equivalence-new \
  /absolute/path/to/frozen-fixed-equivalence
```

An optional third argument sets a new evidence label (default `fixed`) for
another replay of the same archives without overwriting prior results.

This follows an active archive or reads a completed one and writes separate
`fixed-*` evidence. Preserve the supplied binary while replay is running.
The gzip end marker and exact seed counts are checked before completion. Both
runner and replay return a nonzero exit code for any failed shard.

Each record contains the numeric seed, item multiset, full maps and physical
equipment multiset, separated by pipes. This comparator rejects the older
equipment-only streams rather than treating missing cell coverage as a pass.

To exercise the comparator's negative controls against a completed shard:

```sh
python3 tooling/parity/test_equivalence.py --exe target/release/examples/equivalence \
  --oracle-archive tooling/oracle-4.0/.work/equivalence-new/shard-0.oracle.txt.gz
```

This checks an exact record, changed upgrades, duplicate items, changed terrain,
moved equipment, missing floors, missing/duplicate seeds, and oracle errors.

## Regression cases

The debug journal leaves the Halls King's `attrition` page unread. Placing
that page on floor 24 can clear tall grass. For seed 17 (`AAA-AAA-AAR`),
the regression test checks cell 862 in v4.0.4. The page was at cell 1191
in v4.0.0.

The checked-in `v4.0.4-mob-retry-equipment.txt` fixture records three retry failures
from the large run (667551, 1334551, 1334612). They exposed Sewer mob placement
accepting the 31st candidate after Java's retry budget expired, changing later
item draws. The quest-room fixture also checks Mass Grave loot's Skeleton source.

Seed 905410 additionally covers disconnected adjacent Platform Rooms in the
Caves. Their shared wall must preserve the requested solid decorative terrain;
only connected Platform Rooms substitute chasm and restore the doorway. The
wrong wall changes entrance-distance exclusions, mob placement, and later loot.
