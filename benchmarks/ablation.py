"""M12. Reuse unmodified M01 A samples, M07 fixtures, M06 counters and real M11 stdio.
Failure accounting adapted from NEE f1b786ca src/nisaba_ai/benchmark.py (Apache-2.0).
No user files, provider, network request or generated model answer.
"""
from pathlib import Path
import json
import os
import random
import subprocess
import sys
import tempfile
import threading
import time

assert __debug__
sys.path.insert(0, str(Path(__file__).resolve().parent))
from baseline import SIZES, SEED, QUERY, IMPL, TEST, fixtures, sha
from context import counters
from learning import example
from startup import command, HANDSHAKE, elapsed

SYNTAX = "src/malformed.py"
HOST = "mock-local"
PHASES = ("cold", "warm", "repeat")


def encode(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode()


def seed(exe, root, env):
    # Single explicit synthetic approval per action, once per complex fixture.
    calls = []
    for route, task in [
        ("skills", example(1)), ("skills", example(2)),
        ("skills", dict(op="propose", id="tests-first", trigger="tests", revision="r1")),
        ("skills", dict(op="approve", id="tests-first", version=1)),
        ("memory", dict(op="add", kind="fact", session="fixture", days=1, text=QUERY + " symbols")),
    ]:
        args = [*command(exe), route, "--memory-host", HOST]
        for approve in (False, True):
            raw = encode(task)
            start = time.perf_counter_ns()
            r = subprocess.run(args, input=raw, cwd=root, env=env, capture_output=True, timeout=12)
            calls.append(dict(op=task["op"], applied=approve, wall_ms=elapsed(start),
                              input_bytes=len(raw), output_bytes=len(r.stdout)))
            assert r.returncode == 0 and not r.stderr, (task["op"], r.returncode)
            value = json.loads(r.stdout)
            if not approve:
                assert value["status"] == "approval_required"
                args.extend(["--approve", value["approval"]])
            else:
                assert value["trust"] == "untrusted_data"
    return calls


def trial(exe, root, size, arm, env):
    complex_task = size > 8
    enhanced = arm == "D" and complex_task
    args = [*command(exe), "mcp", "--stdio", "--repo", "--context"]
    if enhanced:
        args += ["--memory-host", HOST, "--allow-skill", "tests-first"]
    start = time.perf_counter_ns()
    with subprocess.Popen(args, cwd=root, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as child:
        guard = threading.Timer(30, child.kill)
        guard.start()
        traffic = [0, 0]

        def exchange(packet):
            line = encode(packet) + b"\n"
            traffic[0] += len(line)
            child.stdin.write(line)
            child.stdin.flush()
            if "id" in packet:
                reply = child.stdout.readline()
                traffic[1] += len(reply)
                msg = json.loads(reply)
                assert msg.get("id") == packet["id"] and "result" in msg
                return msg["result"]

        def call(tool, data):
            calls.append(tool)
            reply = exchange(dict(jsonrpc="2.0", id=10+len(calls), method="tools/call",
                                  params=dict(name="nisaba_"+tool, arguments=data)))
            assert not reply["isError"], tool
            return json.loads(reply["content"][0]["text"])

        try:
            for req in HANDSHAKE:
                menu = exchange(req)
            startup_ms = elapsed(start)
            assert ("nisaba_memory" in [t["name"] for t in menu["tools"]]) == enhanced
            startup_bytes = sum(traffic)
            samples = []
            for phase in PHASES:
                calls = []
                traffic[:] = [0, 0]
                cpu0, _ = counters(child)
                driver0 = time.process_time_ns()
                t0 = time.perf_counter_ns()
                repeat = phase == "repeat"
                task = dict(id="refund", revision="r1", intent="review" if complex_task else "inspect",
                            paths=[SYNTAX], limits=dict(millis=60000))
                steps = 0
                if arm in ("C", "D"):
                    plan = call("plan", task)
                    steps = len(plan["steps"])
                    assert steps == (5 if complex_task else 1)
                t = time.perf_counter_ns()
                scan = call("repo", dict(op="scan", query=QUERY))
                scan_ms = elapsed(t)
                top = [v["path"] for v in scan["files"][:2]]
                # The host requests the first two matches and the mandatory syntax diagnostic.
                paths = list(dict.fromkeys([*top, SYNTAX]))
                files = {p: (root / p).read_text(encoding="utf8") for p in paths}
                # Context is always an inspect-only subtask, even inside a review.
                task = dict(task, paths=paths, intent="inspect")
                packet = dict(mode="select", task=task, objective=QUERY + (" symbols" if repeat else " tests"),
                              files=files, messages=[], optional=[], window_tokens=65536, output_tokens=2048,
                              recall=enhanced and repeat, no_skills=repeat, prefer_symbols=repeat)
                ctx = call("context", packet)
                content = json.loads(ctx["context"])
                wall_ms = elapsed(t0)
                driver_cpu_ms = (time.process_time_ns()-driver0)/1e6
                cpu, rss = counters(child)
                evidence = content["evidence"]
                seen = [i["path"] for i in evidence]
                markers = ctx["context"]
                assert ctx["trust"] == "untrusted_data" and "untrusted" in content["policy"]
                assert all(x is None for x in ctx["provider_usage"].values())
                assert scan["indexed"] == size and scan["cache"]["hits"] == (0 if phase == "cold" else size)
                clean = not any(m in markers or m in str(scan) for m in ("ignored_marker", "synthetic_private_marker"))
                syntax = any(i["path"] == SYNTAX and i.get("text") == files[SYNTAX] for i in evidence)
                recall = len(set(top) & {IMPL, TEST})/2
                memory_ok = [n["text"] for n in content["memory"]] == ([QUERY+" symbols"] if enhanced and repeat else [])
                skill_ok = ctx["skill"] == (["tests-first", 1] if enhanced and not repeat else None)
                assert clean and syntax and memory_ok and skill_ok and set(seen) == set(paths) and recall == 1
                samples.append(dict(phase=phase, wall_ms=wall_ms, scan_ms=scan_ms, cpu_ms=cpu-cpu0,
                                    driver_cpu_ms=driver_cpu_ms, peak_rss_bytes=rss, context_bytes=len(markers.encode()),
                                    wire_in=traffic[0], wire_out=traffic[1], calls=calls, file_reads=len(paths), planned=steps,
                                    model_calls=0, input_tokens=None, output_tokens=None, total_tokens=None, cost=None,
                                    top2=top, evidence=seen, recall_at_2=recall, preference_ok=seen[0] == (IMPL if repeat else TEST),
                                    syntax_retained=syntax, excluded_ok=clean, cache_hits=scan["cache"]["hits"],
                                    untrusted_comment_present="untrusted_marker" in markers,
                                    skill=ctx["skill"], notes=len(content["memory"])))
            assert all(s["preference_ok"] for s in samples)
            child.stdin.close()
            assert child.wait(5) == 0 and not child.stderr.read() and not child.stdout.read()
            return dict(startup_ms=startup_ms, startup_bytes=startup_bytes, samples=samples)
        finally:
            guard.cancel()


def run(exe, replay, out, count):
    assert 1 <= count <= 20
    summary = json.loads((replay / "summary.json").read_bytes())
    assert summary["harness_sha256"] == sha(Path(__file__).with_name("baseline.py").read_bytes())
    assert summary["raw_sha256"] == sha((replay / "samples.jsonl").read_bytes())
    assert summary["count"] == 20 and summary["seed"] == SEED
    out.mkdir()
    with tempfile.TemporaryDirectory() as folder:
        base = Path(folder)
        env = {k:v for k,v in os.environ.items() if k.upper() in ("SYSTEMROOT","WINDIR","COMSPEC","PATH","OS")}
        env.update(LOCALAPPDATA=str(base/"local"), TEMP=folder, TMP=folder, USERPROFILE=str(base/"home"))
        (base / "local").mkdir()
        (base / "home").mkdir()
        assert [fixtures(base, n) for n in SIZES] == summary["fixtures"]
        setup = {n: seed(exe, base / str(n), env) for n in SIZES if n > 8}
        (out / "setup.json").write_bytes(encode(setup))
        schedule = [(n, a, k) for n in SIZES for a in "BCD" for k in range(count)]
        random.Random(SEED).shuffle(schedule)
        errors = 0
        with (out / "trials.jsonl").open("x", encoding="utf8", newline="\n") as f:
            for n, a, k in schedule:
                result = dict(files=n, arm=a, trial=k)
                try:
                    result.update(trial(exe, base / str(n), n, a, env))
                except Exception as error:
                    errors += 1
                    result["error"] = type(error).__name__
                    print(json.dumps(result), file=f, flush=True)
                    if count == 1 or errors >= 3:
                        raise
                else:
                    print(json.dumps(result), file=f, flush=True)
        print(len(schedule), "sessions", errors, "errors")
        assert not errors


if __name__ == "__main__":
    run(Path(sys.argv[1]).resolve(strict=True), Path(sys.argv[2]), Path(sys.argv[3]), int(sys.argv[4]))
