#!/usr/bin/env python3
"""Java's best rate: its fastest 10 seconds in a run long enough to warm up.

Run tooling/java-finder/build.sh first. The crossbow query takes over a minute
to reach full speed. Which JVM settings win depends on the query, so try both.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import time

WORK = Path(__file__).resolve().parents[1] / 'java-finder/.work'
QUERIES = {  # Arguments and seeds per request.
    'crossbow': (['--item', 'Crossbow', '--upgrade', '5', '--floors', '19',
                  '--skip-boss-floors', '--no-vault'], 8),
    'four-trinkets': (['--four-trinket-garden'], 4_000),
}
JVM = {
    'small': ['-Xms128m', '-Xmx512m', '-XX:ActiveProcessorCount=1'],
    'large': ['-Xms1g', '-Xmx1g', '-Xmn768m', '-XX:+UseSerialGC', '-XX:+AlwaysPreTouch'],
}


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('query', choices=QUERIES)
    parser.add_argument('--jvm', choices=JVM, default='small')
    parser.add_argument('--seconds', type=int, default=160)
    parser.add_argument('--workers', type=int, default=os.cpu_count())
    parser.add_argument('--java', default='java')
    args = parser.parse_args()
    if args.seconds < 10 or args.workers < 1:
        parser.error('at least 10 seconds and one worker required')
    jars = list(WORK.glob('ShatteredPD-*-Java.jar'))
    if not jars:
        parser.error('run tooling/java-finder/build.sh first')
    query, batch = QUERIES[args.query]
    command = [args.java, *JVM[args.jvm], '-cp', f'{WORK / "classes"}{os.pathsep}{jars[0]}',
               'com.shatteredpixel.shatteredpixeldungeon.JarSeedFinder',
               '--stream', '--warmup', '0', *query]
    processes = [subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, text=True)
                 for _ in range(args.workers)]
    try:
        for process in processes:
            assert json.loads(process.stdout.readline())['ready']
        began = time.perf_counter()

        def search(index):
            process, seed, previous, requests = processes[index], index * 10 ** 10, 0.0, []
            while previous < args.seconds:
                process.stdin.write(json.dumps({'seeds': list(range(seed, seed + batch))}) + '\n')
                process.stdin.flush()
                reply = json.loads(process.stdout.readline())
                assert reply['tested'] == batch
                seed += batch
                now = time.perf_counter() - began
                requests.append((previous, now, len(reply['matches'])))
                previous = now
            return requests
        with ThreadPoolExecutor(args.workers) as pool:
            requests = [row for rows in pool.map(search, range(args.workers)) for row in rows]
    finally:
        for process in processes:
            process.kill()
            process.wait()

    def rate(start, end):
        """Seeds/second in a window, sharing out requests that cross its edges."""
        return sum(batch * max(0, min(b, end) - max(a, start)) / (b - a)
                   for a, b, _ in requests) / (end - start)
    curve = [round(rate(start, start + 10)) for start in range(0, args.seconds - 9, 10)]
    print(json.dumps({'query': args.query, 'jvm': args.jvm, 'workers': args.workers,
                      'best_seeds_per_second': max(curve), 'per_10_seconds': curve,
                      'seeds': len(requests) * batch,
                      'matches': sum(matches for *_, matches in requests)}))


if __name__ == '__main__':
    main()
