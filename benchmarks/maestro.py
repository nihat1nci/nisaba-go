"""M03 offline latency regression check. Adapted from M02 host-check.py.

Run on a trusted local build with a new results file. No provider traffic,
workspace changes, or project execution. Each session uses a new process.
"""
import hashlib
import json
import math
from pathlib import Path
import statistics
import subprocess
import sys
import threading
import time


def check(ok):
    if not ok:
        raise ValueError("Unexpected offline MCP response")


def elapsed(start):
    return (time.perf_counter_ns() - start) / 1e6


def send(child, request):
    child.stdin.write(json.dumps(request, separators=(",", ":")).encode() + b"\n")
    child.stdin.flush()
    if "id" in request:
        reply = json.loads(child.stdout.readline())
        check(reply["id"] == request["id"] and reply["jsonrpc"] == "2.0")
        return reply["result"]


def measure(exe, root, handshake):
    start = time.perf_counter_ns()
    with subprocess.Popen([*exe, "mcp", "--stdio"], cwd=root, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        creation = elapsed(start)
        watchdog = threading.Timer(20, child.kill)
        watchdog.start()
        try:
            check(send(child, handshake[0])["protocolVersion"] == "2025-11-25")
            send(child, handshake[1])
            tools = send(child, handshake[2])["tools"]
            ready = elapsed(start)
            check([x["name"] for x in tools] == [
                "nisaba_doctor", "nisaba_review", "nisaba_evaluate",
                "nisaba_plan", "nisaba_simulate"])
            row = {"create_ms": creation, "ready_ms": ready}
            for group, (name, args) in enumerate([
                    ("nisaba_doctor", {}),
                    ("nisaba_simulate", {"id": "fixture", "revision": "r1", "intent": "inspect"})]):
                samples = []
                for i in range(100):
                    request = {"jsonrpc": "2.0", "id": 100 + group * 100 + i,
                               "method": "tools/call", "params": {"name": name, "arguments": args}}
                    before = time.perf_counter_ns()
                    result = send(child, request)
                    samples.append(elapsed(before))
                    check(result["isError"] is False)
                    response = json.loads(result["content"][0]["text"])
                    if name == "nisaba_doctor":
                        check(response["ready"] and response["capabilities"]["maestro"] == "supported")
                        check(all(response[k] is False for k in (
                            "network", "project_execution", "python_required", "telemetry")))
                    else:
                        usage = response["snapshot"]["usage"]
                        check(response["simulated"] and not response["persisted"])
                        check(response["state"] == "completed" and usage["steps"] == 1
                              and usage["tool_calls"] == 1 and usage["agent_calls"] == 0)
                row[name] = samples
            child.stdin.close()
            check(child.wait(5) == 0 and not child.stdout.read() and not child.stderr.read())
        finally:
            watchdog.cancel()
    return row


def stats(samples):
    return dict(n=len(samples), p50_ms=statistics.median(samples),
                p95_ms=sorted(samples)[math.ceil(len(samples) * .95) - 1], max_ms=max(samples))


def main():
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from startup import command
    exe, root, output = map(Path, sys.argv[1:])
    fixture = json.loads((root / "tests/fixtures/nee-mcp.json").read_bytes())
    rows = []
    for _ in range(20):
        rows.append(measure(command(exe.resolve(strict=True)), root, fixture["requests"][:3]))
        if rows[-1]["ready_ms"] > 5000:
            break
    summary = {name: stats([r[name] for r in rows]) for name in ("create_ms", "ready_ms")}
    for name in ("nisaba_doctor", "nisaba_simulate"):
        summary[name] = stats([v for r in rows for v in r[name]])
    with output.open("x", encoding="utf8") as f:
        json.dump(dict(sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
                       summary=summary, trials=rows), f)
    print(json.dumps(summary))
    if len(rows) < 20:
        raise SystemExit("Startup exceeded five seconds. Stopped repeated runs.")


if __name__ == "__main__":
    main()
