"""Exercise an approved Windows installation with different caller TMP/TEMP roots."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from startup import command


def run(runtime, project, profile, build, ordinary, output):
    roots = {"build": build, "ordinary": ordinary}
    for directory in (project, profile, *roots.values()):
        if not directory.is_absolute() or not directory.is_dir():
            raise ValueError("Use existing absolute paths in an isolated test profile")
    if build.samefile(ordinary) or output.exists():
        raise ValueError("Use distinct roots and a fresh report")
    work = profile / "Temp"
    def leftovers():
        return {f for parent in (profile, work) for f in parent.glob("nisaba-*")}
    initial = leftovers()
    samples = []
    for i in range(20):
        for group in (("build", "ordinary") if i % 2 == 0 else ("ordinary", "build")):
            folder = str(roots[group])
            env = dict(os.environ, LOCALAPPDATA=str(profile), TEMP=folder, TMP=folder)
            start = time.perf_counter()
            proc = subprocess.run([*command(runtime), "memory", "--memory-host", "codex"],
                                  cwd=project, env=env, input=b'{"op":"read"}\n',
                                  capture_output=True, timeout=10)
            elapsed = round((time.perf_counter() - start) * 1000, 3)
            valid = (not proc.returncode and not proc.stderr and
                     json.loads(proc.stdout)["data"]["notes"] == [] and leftovers() == initial)
            samples.append(dict(group=group, ms=elapsed, code=proc.returncode, valid=valid))
    medians = {key:statistics.median(r["ms"] for r in samples if r["group"] == key) for key in roots}
    passed = all(r["valid"] and r["ms"] < 2000 for r in samples)
    report = dict(samples=samples, medians=medians, passed=passed,
                  module=hashlib.sha256((runtime.parent/"nisaba_native.pyd").read_bytes()).hexdigest())
    with output.open("x", encoding="utf8") as file:
        json.dump(report, file, indent=2)
    print(medians, "max", max(r["ms"] for r in samples), "passed", passed)
    if not passed:
        raise SystemExit(1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ("runtime", "project", "profile", "build", "ordinary", "output"):
        parser.add_argument(field, type=Path)
    run(**vars(parser.parse_args()))
