"""Check the installed Windows executable, separating process creation and MCP readiness."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from maestro import send, stats, elapsed, check

ROOT = Path(__file__).resolve().parents[1]
HANDSHAKE = json.loads((ROOT / "tests/fixtures/nee-mcp.json").read_bytes())["requests"][:3]
MODES = {
    "core": [],
    "memory": ["--memory-host", "startup"],
    "skills": ["--memory-host", "startup", "--allow-skill", "tests-first"],
    "context": ["--memory-host", "startup", "--allow-skill", "tests-first", "--context"],
    "repo": ["--repo"],
}


def command(exe):
    """Actual host command, including the Windows package's isolated Python front end."""
    if exe.name == "nisaba.py":
        return [str(exe.parent/"nisaba-hermes/python.exe"), "-I", "-S", "-B", "-X", "utf8", str(exe)]
    return [str(exe)]


def session(exe, mode, folder):
    # Keep the clean workspace distinct from OS and security software temp files.
    env = dict(os.environ, LOCALAPPDATA=tempfile.gettempdir())
    start = time.perf_counter_ns()
    with subprocess.Popen([*command(exe), "mcp", "--stdio", *MODES[mode]], cwd=folder, env=env,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        creation = elapsed(start)
        watchdog = threading.Timer(10, child.kill)
        watchdog.start()
        try:
            check(send(child, HANDSHAKE[0])["protocolVersion"] == "2025-11-25")
            send(child, HANDSHAKE[1])
            tools = send(child, HANDSHAKE[2])["tools"]
            ready = elapsed(start)
            expected = {"nisaba_review", "nisaba_doctor", "nisaba_plan", "nisaba_simulate", "nisaba_evaluate"}
            if mode == "repo":
                expected.add("nisaba_repo")
            if mode not in ("core", "repo"):
                expected.add("nisaba_memory")
            if mode in ("skills", "context"):
                expected.add("nisaba_skill_review")
            if mode == "context":
                expected.add("nisaba_context")
            check(len(tools) == len(expected) and {t["name"] for t in tools} == expected)
            # Reuse this live connection. No new process or memory request per discovery call.
            samples = []
            for index in range(20):
                request = dict(HANDSHAKE[2], id=index + 50)
                before = time.perf_counter_ns()
                check(send(child, request)["tools"] == tools)
                samples.append(elapsed(before))
            child.stdin.close()
            check(child.wait(5) == 0 and not child.stdout.read() and not child.stderr.read())
            return dict(create_ms=creation, ready_ms=ready, mode=mode,
                        protocol_ms=ready - creation, repeated_list_ms=stats(samples))
        finally:
            watchdog.cancel()


@contextmanager
def empty_workspace():
    root = Path(tempfile.mkdtemp())
    try:
        yield str(root)
    finally:
        # A Windows handle may outlive process exit. Only remove our own empty folder.
        for delay in (0.05, 0.1, 0.2, 0.4, 0.8, None):
            try:
                root.rmdir()
                break
            except PermissionError as error:
                if getattr(error, "winerror", None) != 32 or delay is None:
                    raise
                time.sleep(delay)


def measure(exe, output):
    rows = []
    with empty_workspace() as temp:
        for mode in MODES:
            for _ in range(20):
                rows.append(session(exe, mode, temp))
                if rows[-1]["ready_ms"] >= 2000:
                    break
            if rows[-1]["ready_ms"] >= 2000:
                break
        check(not list(Path(temp).iterdir()))
        # Record all measured calls even if Windows delays releasing the test directory.
        timing = {mode: stats([r["ready_ms"] for r in rows if r["mode"] == mode])
                  for mode in MODES if any(r["mode"] == mode for r in rows)}
        passed = len(rows) == 20 * len(MODES) and all(
            v["p95_ms"] < 100 and v["max_ms"] < 2000 for v in timing.values())
        data = dict(sha256=hashlib.sha256(exe.read_bytes()).hexdigest(), summary=timing, passed=passed, trials=rows)
        with output.open("x", encoding="utf8") as file:
            json.dump(data, file)
        print(json.dumps(timing))
    if not passed:
        raise SystemExit("Startup check failed. Inspect create_ms and protocol_ms before packaging.")
    return data


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    measure(args.exe.resolve(strict=True), args.output)
