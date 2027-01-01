#!/usr/bin/env python3
"""Compare CPU-only releases on fixed seed ranges with one worker.

On Linux, pin the entire invocation with taskset -c <cpu>. Each trial runs
all binaries sequentially. Rotate three binaries or alternate two to limit drift.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import statistics
import string
import subprocess
import tempfile

from quick import QUERIES, cpu_name


CASES = {name: (query, *check) for name, (query, _, check) in QUERIES.items()}
CASES.update({
    # An ordinary weapon from a heap stays possible through floor 19. No
    # quest, vault, room, identity-deck or trinket preflight can reject it.
    'Full depth 19': (
        {'max_depth': 19, 'requirements': [
            {'kind': 'weapon', 'source': 'heap', 'upgrade': 2}]}, 5_000, 1500),
    'CLI default': (None, 12_000, 297),
    'Statue weapon +2': (
        {'max_depth': 9, 'requirements': [
            {'kind': 'weapon', 'upgrade': 2, 'source': 'statue'}]}, 5_000, 167),
    'Weapon +3': (
        {'max_depth': 9, 'requirements': [
            {'kind': 'weapon', 'upgrade': 3}]}, 5_000, 440),
    'Vault Thorns plate +3': (
        {'max_depth': 19, 'requirements': [
            {'item': 'plate_armor', 'upgrade': 3, 'effect': ['Thorns'],
             'source': 'vault_treasure'}]}, 20_000, 422),
})


def search(binary, query_file, seeds):
    cmd = [binary, '--workers', '1', '--no-gpu', '-b', str(seeds)]
    if query_file:
        cmd.extend(['-i', query_file])
    out = subprocess.check_output(cmd, text=True)
    fields = dict(re.findall(r'^([A-Za-z ]+): ([\d.]+)', out, re.M))
    if (int(fields['Workers']) != 1 or int(fields['Seeds tested']) != seeds
            or 'Preflight: GPU' in out):
        raise SystemExit(f'unexpected benchmark configuration\n{out}')
    return int(fields['Matches']), float(fields['Elapsed'])


def compare(args, name, query_file, seeds, expected):
    times = {'before': [], 'after': []}
    if args.pgo:
        times['pgo'] = []
    modes = list(times)
    for run in range(args.runs):
        offset = run % len(modes)
        for mode in modes[offset:] + modes[:offset]:
            matches, elapsed = search(getattr(args, mode), query_file, seeds)
            if matches != expected or elapsed <= 0:
                raise SystemExit(f'{name} {mode}: {matches} matches (expected {expected}), '
                                 f'{elapsed}s elapsed')
            times[mode].append(elapsed)
            print(f'  {mode:6} {elapsed:7.3f}s  {seeds / elapsed:12,.0f} seeds/s  '
                  f'{matches} matches', flush=True)
    result = {'seeds': seeds, 'matches': expected}
    for mode, seconds in times.items():
        rate = statistics.median(1 / t for t in seconds)
        result[mode] = {'seconds': seconds, 'seeds_per_second': seeds * rate,
                        'matches_per_second': expected * rate}
    result['gain'] = result['after']['seeds_per_second'] / result['before']['seeds_per_second'] - 1
    print(f"  release {result['gain']:+.1%}", flush=True)
    if args.pgo:
        result['pgo_gain'] = result['pgo']['seeds_per_second'] / result['before']['seeds_per_second'] - 1
        print(f"  profile-guided {result['pgo_gain']:+.1%}", flush=True)
    return result


def check_scout(before, after, pgo):
    """Compare the printed floor-by-floor results independently of timings."""
    digest = hashlib.sha256()
    for i in range(1024):
        seed = (i * 3_355_211_884_971 + 812_345_678_901) % 26**9
        letters = ''.join(string.ascii_uppercase[seed // (26**k) % 26] for k in range(8, -1, -1))
        code = f'{letters[:3]}-{letters[3:6]}-{letters[6:]}'
        old = subprocess.check_output([before, '--scout', code])
        for binary in filter(None, (after, pgo)):
            if old != subprocess.check_output([binary, '--scout', code]):
                raise SystemExit(f'scout output differs for {code} on {binary}')
        digest.update(old)
    print('1,024 scout reports matched. SHA-256', digest.hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--before', type=Path, required=True)
    parser.add_argument('--after', type=Path, required=True)
    parser.add_argument('--pgo', type=Path, help='optional third profile-guided binary')
    parser.add_argument('--runs', type=int, default=3, help='rounds per query')
    parser.add_argument('--scout-only', action='store_true',
                        help='compare 1,024 dispersed scout reports and skip timings')
    parser.add_argument('--json', type=Path, help='save raw times and median rates')
    parser.add_argument('--query', action='append', choices=CASES, help='repeat to select cases')
    args = parser.parse_args()
    if args.runs < 1:
        parser.error('--runs must be positive')
    args.before = args.before.resolve(strict=True)
    args.after = args.after.resolve(strict=True)
    if args.pgo:
        args.pgo = args.pgo.resolve(strict=True)
    os.environ['RAYON_NUM_THREADS'] = '1'
    if args.scout_only:
        check_scout(args.before, args.after, args.pgo)
        return
    affinity = sorted(os.sched_getaffinity(0)) if hasattr(os, 'sched_getaffinity') else None
    results = {'cpu': cpu_name(), 'affinity': affinity, 'workers': 1, 'gpu': False, 'queries': {}}
    print(results['cpu'], flush=True)
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / 'query.json'
        for name in args.query or CASES:
            query, seeds, expected = CASES[name]
            print(name, flush=True)
            if query:
                path.write_text(json.dumps(query))
            results['queries'][name] = compare(args, name, path if query else None, seeds, expected)
            if args.json:
                args.json.write_text(json.dumps(results, indent=2) + '\n')


if __name__ == '__main__':
    main()
