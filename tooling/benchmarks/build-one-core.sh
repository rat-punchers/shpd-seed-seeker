#!/usr/bin/env bash
# Build a CPU-only CLI tuned for the local CPU with a fresh profile. Run from the repository root:
#   bash tooling/benchmarks/build-one-core.sh
#   TRAIN_CPU=4 bash tooling/benchmarks/build-one-core.sh  # Linux, if CPU 4 is allowed
# Pass target/one-core/pgo/seed-seeker to one_core.py as --pgo.
# The binary may require instructions unavailable on other processors.
set -euo pipefail
cd "$(dirname "$0")/../.."

host="$(rustc -vV | sed -n 's/^host: //p')"
profdata="$(rustc --print target-libdir)/../bin/llvm-profdata"
if [[ ! -x "$profdata" ]]; then
    echo "Missing $profdata. Install the matching tools with rustup component add llvm-tools." >&2
    exit 1
fi

out="$PWD/target/one-core/pgo"
mkdir -p "$out"
# Fresh paths keep Cargo from reusing a binary built with an older profile.
work="$(mktemp -d "$out/train.XXXXXXXX")"
trap 'rm -rf "$work"' EXIT
raw="$work/raw"
mkdir "$raw"
profile="$work/seed-seeker.profdata"
export CARGO_TARGET_DIR="$work/build"
binary="$CARGO_TARGET_DIR/$host/release/seed-seeker"
export RAYON_NUM_THREADS=1
if [[ -n "${TRAIN_CPU:-}" ]]; then
    # Only training is single-core. Leave the compiler its four jobs.
    run=(taskset -c "$TRAIN_CPU" "$binary")
else
    run=("$binary")
fi

# Keep both builds on the same target and Cargo unit graph. Explicit --target
# also keeps the host build scripts and proc macros out of the training data.
build=(cargo build --locked --release --jobs 4 --target "$host"
    -p shpd-seedfinder-cli --bin seed-seeker --no-default-features)
if [[ "$host" == *-apple-darwin ]]; then
    # Apple Clang and rustc can use incompatible versions of LLVM's profile ABI.
    export CFLAGS="${CFLAGS:+$CFLAGS }-fno-profile-generate -fno-profile-use"
fi

cpu="${TARGET_CPU:-native}"
flags="-Ctarget-cpu=$cpu"$'\x1f'
echo "Building the instrumented CLI for $host ($cpu)"
CARGO_ENCODED_RUSTFLAGS="${flags}-Cprofile-generate=$raw" "${build[@]}"

train_query() {
    local name="$1" seeds="$2"
    local query="$work/$name.json" log="$work/$name.log"
    cat > "$query"
    echo "Training $name on $seeds seeds"
    LLVM_PROFILE_FILE="$raw/$name-%m.profraw" \
        "${run[@]}" --workers 1 --no-gpu --items "$query" --benchmark "$seeds" > "$log"
    if ! grep -Fxq 'Workers: 1' "$log" || ! grep -Fxq "Seeds tested: $seeds" "$log"; then
        cat "$log" >&2
        exit 1
    fi
}

# Train on different queries from the timed cases in one_core.py.
# Cover early exits, full Halls runs, alternative slots, automatic trinkets,
# the Imp's choices, vault-only treasure and the fast offer filter.
train_query prison 1800 <<'JSON'
{"max_depth":8,"requirements":[{"kind":"armor","upgrade":2,"effect":"any_enchantment"}]}
JSON
train_query caves 2200 <<'JSON'
{"max_depth":14,"requirements":[
  {"any_of":[{"item":"scimitar","effect":["Blazing","Projecting"]},{"item":"mace","upgrade":2}]},
  {"item":"ring_arcana","upgrade":1}]}
JSON
train_query halls 2400 <<'JSON'
{"max_depth":24,"auto_apply_trinket":true,"requirements":[
  {"kind":"weapon","effect":["Kinetic","Chilling"]},{"item":"wand_fireblast","upgrade":1}]}
JSON
train_query imp 2800 <<'JSON'
{"max_depth":18,"requirements":[{"item":"katana","upgrade":5}]}
JSON
train_query vault 5000 <<'JSON'
{"max_depth":19,"requirements":[
  {"kind":"armor","upgrade":3,"effect":["Potential","Flow"],"source":"vault_treasure"}]}
JSON
train_query offers 2000000 <<'JSON'
{"max_depth":12,"floor_requirements":[{"depth":8,"feeling":"secrets"}],
 "requirements":[{"item":"exotic_crystals"},{"item":"salt_cube"},{"item":"vial_of_blood"}]}
JSON

"$profdata" merge -j 1 -o "$profile" "$raw"/*.profraw
echo "Building the profile-guided CLI for $host"
CARGO_ENCODED_RUSTFLAGS="${flags}-Cprofile-use=$profile" "${build[@]}"
mv "$profile" "$out/seed-seeker.profdata"
mv "$binary" "$out/seed-seeker"
echo "$out/seed-seeker"
