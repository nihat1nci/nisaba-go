"""M07 offline Windows MCP benchmark. Reuse the frozen M01 fixtures and M06 counters."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time

assert __debug__
sys.path.insert(0, str(Path(__file__).resolve().parent))
from baseline import fixtures, IMPL, TEST, QUERY, SIZES
from context import counters
from startup import command, HANDSHAKE, send, stats, elapsed


def scan(child, **options):
    args = dict(op="scan", query=QUERY, **options)
    r = send(child, dict(jsonrpc="2.0", id=40, method="tools/call",
                         params=dict(name="nisaba_repo", arguments=args)))
    assert not r["isError"]
    return json.loads(r["content"][0]["text"])


def trial(exe, root, size, heavy):
    fixture = fixtures(root, size)
    work = root / str(size)
    if heavy:
        for p in work.glob("lib*/*.py"):
            with p.open("a", encoding="utf8") as f:
                for i in range(130):
                    f.write(f"def calculate_{i}(input_value): return input_value + {i}\n")
        fixture = {"source_bytes": sum(p.stat().st_size for p in work.glob("*/*.py"))}
    with subprocess.Popen([*command(exe),"mcp","--stdio","--repo"],cwd=work,stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE,stderr=subprocess.PIPE) as child:
        watchdog = threading.Timer(60, child.kill)
        watchdog.start()
        try:
            for msg in HANDSHAKE:
                resp = send(child, msg)
            assert len(resp["tools"]) == 6
            assert any(t["name"] == "nisaba_repo" for t in resp["tools"])
            result = dict(fixture=fixture, size=size, heavy=heavy)
            expected = None
            for name, policy, n in [("cold","use",1),("native","off",15),
                                    ("miss","refresh",15),("warm","use",30)]:
                cpu, _ = counters(child)
                ms = []
                for _ in range(n):
                    start = time.perf_counter_ns()
                    r = scan(child, cache=policy)
                    ms.append(elapsed(start))
                    assert r["indexed"] == size and r["cache"]["hits"] == (size if name == "warm" else 0)
                    top = [i["path"] for i in r["files"][:2]]
                    assert set(top) == {IMPL, TEST}
                    if expected is None:
                        expected = r["files"]
                    assert expected == r["files"]
                stop, rss = counters(child)
                result[name] = dict(**stats(ms), samples_ms=ms, cpu_ms=stop-cpu, peak_rss_bytes=rss,
                                    top_two=top, hits=r["cache"]["hits"], misses=r["cache"]["misses"])
            with (work / IMPL).open("ab") as f:
                f.write(b"\n# new\n")
            partial = scan(child)
            assert partial["cache"]["hits"] == size-1
            result["incremental"] = partial["cache"]
            child.stdin.close()
            assert not child.wait(5) and not child.stderr.read()
            return result
        finally:
            watchdog.cancel()


if __name__ == "__main__":
    exe, out = map(Path, sys.argv[1:])
    data = []
    for size, heavy in [*((k, False) for k in SIZES), (240, True)]:
        with tempfile.TemporaryDirectory() as tmp:
            result = trial(exe.resolve(strict=True), Path(tmp), size, heavy)
            data.append(result)
            print(size, heavy, {k:round(result[k]["p50_ms"],3) for k in ["cold","native","miss","warm"]})
    with out.open("x", encoding="utf8") as f:
        json.dump(dict(sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),results=data),f)
