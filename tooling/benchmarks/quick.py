#!/usr/bin/env python3
"""Quick Seed Seeker benchmark: a prebuilt CLI, about 15 seconds, no build.

Reports median seeds/second per query on the CPU, and on the GPU where the
query can use one. Java is left out on purpose: it is still speeding up after
80 seconds, so a short run would understate it. Use run.sh and
run-four-trinkets.sh for the Java comparison.
"""
import argparse
import json
import os
from pathlib import Path
import platform
import re
import statistics
import subprocess
import tempfile
import time

HERE = Path(__file__).resolve().parent
FOUR_TRINKETS = {
    'auto_apply_trinket': True, 'exclude_blacksmith_rewards': True, 'max_depth': 22,
    'floor_requirements': [
        {'depth': 4, 'feeling': 'grass'},
        {'any_rooms': ['garden', 'secret_garden'], 'depth': 7, 'feeling': 'dark'}],
    'requirements': [{'item': item, 'kind': 'trinket'} for item in (
        'dimensional_sundial', 'rat_skull', 'parchment_scrap', 'petrified_seed')]}
# name: query, uses the GPU, (check seeds, matches known to be in them)
QUERIES = {
    'Runic Blade + Ring of Might': (
        {'max_depth': 19, 'requirements': [
            {'item': 'runic_blade', 'upgrade': 2,
             'effect': ['Grim', 'Corrupting', 'Vampiric', 'Crystal']},
            {'item': 'ring_might', 'upgrade': 2}]},
        False, (20_000, 2)),
    '+5 Crossbow': (
        {'max_depth': 19, 'requirements': [{'item': 'crossbow', 'upgrade': 5}]},
        False, (12_000, 293)),
    'Four trinkets': (FOUR_TRINKETS, True, (20_000_000, 9)),
}


def search(args, query_file, seeds, gpu):
    out = subprocess.run(
        [args.binary, '-i', query_file, '-b', str(seeds), '--workers', str(args.workers),
         *(['--gpu', 'on'] if gpu else ['--no-gpu'])],
        check=True, capture_output=True, text=True).stdout
    def field(name):
        return float(re.search(rf'^{name}: ([\d.]+)', out, re.M)[1])
    return field('Seeds tested'), field('Elapsed'), int(field('Matches'))


def measure(args, query_file, check, gpu):
    """Check a known answer, then size and time equal runs of about `args.seconds`."""
    seeds, expected = check
    _, elapsed, matches = search(args, query_file, seeds, gpu)
    if matches != expected:
        raise SystemExit(f'wrong result: {matches} matches in {seeds} seeds, expected {expected}')
    # The first run is too short to size the timed ones on a fast machine.
    while elapsed < args.seconds / 3:
        seeds = int(seeds * min(20, args.seconds / 2 / max(elapsed, 0.001)))
        _, elapsed, _ = search(args, query_file, seeds, gpu)
    seeds = int(seeds * args.seconds / elapsed)
    rates = [tested / took for tested, took, _ in
             (search(args, query_file, seeds, gpu) for _ in range(args.runs))]
    return {'seeds_per_second': statistics.median(rates), 'lowest': min(rates),
            'highest': max(rates), 'seeds_per_run': seeds}


def gpu_name(args):
    out = subprocess.run([args.binary, '--gpu-info'], capture_output=True, text=True).stdout
    found = re.search(r'^Selected\s*: (.+)$', out, re.M)
    return found[1] if found and not found[1].startswith('none') else None


def cpu_name():
    if platform.system() == 'Darwin':
        return subprocess.check_output(['sysctl', '-n', 'machdep.cpu.brand_string'], text=True).strip()
    if Path('/proc/cpuinfo').exists():
        found = re.search(r'^model name\s*: (.+)$', Path('/proc/cpuinfo').read_text(), re.M)
        if found:
            return found[1]
    return platform.processor() or platform.machine()


def main():
    bundled = HERE / 'seed-seeker'
    built = HERE.parents[1] / 'target/release/seed-seeker'
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--binary', default=str(bundled if bundled.exists() else built))
    parser.add_argument('--workers', type=int, default=os.cpu_count())
    parser.add_argument('--seconds', type=float, default=0.8, help='target length of one timed run')
    parser.add_argument('--runs', type=int, default=3)
    parser.add_argument('--json', type=Path, help='write the results to this file')
    args = parser.parse_args()
    if min(args.workers, args.seconds, args.runs) <= 0:
        parser.error('workers, seconds and runs must be positive')
    if not Path(args.binary).exists():
        parser.error(f'{args.binary} not found; pass --binary or build it')

    began, gpu = time.perf_counter(), gpu_name(args)
    results = {'cpu': cpu_name(), 'workers': args.workers, 'gpu': gpu,
               'load': os.getloadavg()[0], 'queries': {}}
    print(f'{results["cpu"]}, {args.workers} workers, GPU: {gpu or "none"}, '
          f'load {results["load"]:.1f}\n')
    print(f'{"seeds/second":<30}{"rate":>14}   lowest - highest')
    with tempfile.TemporaryDirectory() as directory:
        for name, (query, uses_gpu, check) in QUERIES.items():
            query_file = str(Path(directory) / 'query.json')
            Path(query_file).write_text(json.dumps(query))
            row = results['queries'][name] = {'cpu': measure(args, query_file, check, False)}
            if uses_gpu and gpu:
                row['gpu'] = measure(args, query_file, check, True)
            print(name)
            for mode, value in row.items():
                print(f'  {mode:<28}{value["seeds_per_second"]:>14,.0f}   '
                      f'{value["lowest"]:,.0f} - {value["highest"]:,.0f}', flush=True)
    results['seconds'] = round(time.perf_counter() - began, 1)
    print(f'\nTook {results["seconds"]} s')
    if args.json:
        args.json.write_text(json.dumps(results, indent=2) + '\n')


if __name__ == '__main__':
    main()
