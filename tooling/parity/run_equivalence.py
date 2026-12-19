"""Run disjoint equipment and cell streams against a frozen comparator.
Retains gzip-compressed oracle records, deviations, progress, and exact coverage.
"""
import argparse
import hashlib
import shutil
import concurrent.futures
import gzip
import json
import os
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("count", type=int)
parser.add_argument("workers", type=int, nargs="?", default=1)
parser.add_argument("--output", type=Path, required=True)
parser.add_argument("--exe", type=Path, required=True)
parser.add_argument("--java", help="Java executable in the JDK used for both oracles")
args = parser.parse_args()
COUNT, WORKERS = args.count, args.workers
if not 0 < WORKERS <= COUNT:
    parser.error("require 0 < workers <= count")
WORK = args.output.resolve()
WORK.mkdir(parents=True, exist_ok=False)
java_home = os.environ.get("JAVA_21_HOME") or os.environ.get("JAVA_HOME")
JAVA = args.java or (str(Path(java_home) / "bin/java") if java_home else "java")
env = os.environ.copy()
if args.java:
    executable = shutil.which(args.java)
    if not executable:
        parser.error(f"Java executable not found: {args.java}")
    env["JAVA_21_HOME"] = str(Path(executable).resolve().parents[1])
# Use the same verified release, bootstrap and classpath as the fixture oracle.
ORACLE = ROOT / "tooling/oracle-4.0"
run = json.loads(subprocess.check_output([
    "bash", "run.sh", "--seed", "AAA-AAA-AAA", "--floors", "1", "--format", "json",
], cwd=ORACLE, env=env))["records"][0]
JAR = ORACLE / ".work" / run["game_jar_url"].split("/")[-1]
jar_hash = hashlib.sha256(JAR.read_bytes()).hexdigest()
if jar_hash != run["game_jar_sha256"]:
    raise SystemExit("wrong oracle JAR")
CP = os.pathsep.join(map(str, [ORACLE / ".work/classes", JAR]))
EXE = WORK / ("equivalence.exe" if os.name == "nt" else "equivalence")
shutil.copy2(args.exe.resolve(), EXE)
manifest = {
    "commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
    "dirty": bool(subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT, text=True).strip()),
    "game_version": run["game_version"], "game_build": run["game_version_code"],
    "game_commit": run["game_commit"],
    "jar_sha256": jar_hash, "exe_sha256": hashlib.sha256(EXE.read_bytes()).hexdigest(),
    "java_runtime": subprocess.check_output([JAVA, "-version"], stderr=subprocess.STDOUT, text=True).strip(),
    "start": 0, "count": COUNT, "workers": WORKERS, "floors": 24,
    "vault": True, "challenges": 0, "hero": "Warrior",
    "comparison_fields": ["floor", "source", "item", "upgrade", "cursed", "effect", "branch", "cell", "width", "height", "terrain_cells"],
    "comparison": "exact sorted multisets, duplicate entries retained",
    "scope": "catalog equipment, artifacts and initial catalyst offers; physical equipment and artifact cells; full terrain arrays on 20 regular floors and the vault; boss terrain, consumables, quantities, mob identities, custom visual tiles, secret flags and accessibility groups are not compared",
}
(WORK / "manifest.json").write_text(json.dumps(manifest, indent=2))

def worker(index):
    start=COUNT*index//WORKERS
    end=COUNT*(index+1)//WORKERS
    prefix=WORK/f"shard-{index}"
    began=time.time()
    with open(str(prefix)+".java.log","wb") as je, open(str(prefix)+".rust.log","wb") as re, open(str(prefix)+".diff.jsonl","wb") as out, gzip.open(str(prefix)+".oracle.txt.gz","wb",compresslevel=1) as archive:
        rust=subprocess.Popen([str(EXE),str(start),str(end-start)],stdin=subprocess.PIPE,stdout=out,stderr=re)
        java=subprocess.Popen([JAVA,"-Xmx768m","-XX:+UseParallelGC","-XX:ActiveProcessorCount=1","-cp",CP,"com.shatteredpixel.shatteredpixeldungeon.BatchEquipmentOracle",str(start),str(end-start)],stdout=subprocess.PIPE,stderr=je)
        try:
            while True:
                block=java.stdout.read(65536)
                if not block:break
                archive.write(block)
                rust.stdin.write(block)
            java.stdout.close(); rust.stdin.close()
            jr=java.wait();rr=rust.wait()
        except BaseException:
            java.terminate();rust.terminate();java.wait();rust.wait();raise
    result={"shard":index,"start":start,"end_exclusive":end,"java_exit":jr,"rust_exit":rr,"elapsed":time.time()-began}
    Path(str(prefix)+".done.json").write_text(json.dumps(result,indent=2))
    return result

began=time.time()
(WORK/"run.json").write_text(json.dumps({"pid":os.getpid(),"started_at":began,"count":COUNT,"workers":WORKERS},indent=2))
with concurrent.futures.ThreadPoolExecutor(max_workers=WORKERS) as pool:
    jobs=[pool.submit(worker,n) for n in range(WORKERS)]
    while not all(j.done() for j in jobs):
        time.sleep(5)
        progress=[]
        for n in range(WORKERS):
            log=WORK/f"shard-{n}.rust.log"
            lines=log.read_text(errors="replace").splitlines() if log.exists() else []
            last=next((x for x in reversed(lines) if x.startswith("PROGRESS ")),"")
            progress.append({"shard":n,"status":last})
        (WORK/"progress.json").write_text(json.dumps({"elapsed":time.time()-began,"workers":progress},indent=2))
    results=[j.result() for j in jobs]
(WORK/"completed.json").write_text(json.dumps({"elapsed":time.time()-began,"shards":results},indent=2))
print(json.dumps(results),flush=True)
sys.exit(0 if all(r["java_exit"] == 0 and r["rust_exit"] == 0 for r in results) else 1)
