"""M06 offline Windows comparison. Reuses NEE f1b786ca benchmarks/m04/measure.py
and M01 process accounting. Developer only, with both tiktoken vocabularies cached."""
import ctypes
from ctypes import wintypes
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
from context_cases import cases
from startup import command, HANDSHAKE, send, stats, elapsed

VOCAB = {
    "9b5ad71b2ce5302211f9c61530b329a4922fc6a4": "223921b76ee99bde995b7ff738513eef100fb51d18c93597a113bcffe865b2a7",
    "fb374d419588a4632f3f557e76b4b70aebbca790": "446a9538cb6c348e3516120d7c08b09f57c36495e2acfffe59a5bf8b0cfb1a2d",
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def encode(obj):
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":")).encode()


def counters(child):
    class Memory(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
            (key, ctypes.c_size_t) for key in ("peak", "ws", "a", "b", "c", "d", "e", "f")]

    proc = wintypes.HANDLE(int(child._handle))
    mem = Memory()
    mem.cb = ctypes.sizeof(mem)
    assert ctypes.WinDLL("psapi").GetProcessMemoryInfo(proc, ctypes.byref(mem), mem.cb)
    times = [ctypes.c_ulonglong() for _ in range(4)]
    assert ctypes.WinDLL("kernel32").GetProcessTimes(proc, *(ctypes.byref(t) for t in times))
    return (times[2].value + times[3].value) / 10000, mem.peak


def check(name, req, expected, mode, data):
    payload = json.loads(data["context"])
    assert data["trust"] == "untrusted_data" and data["skill"] is None
    assert not any(x is not None for x in data["provider_usage"].values())
    assert payload["messages"] == req["messages"] and payload["objective"] == req["objective"]
    assert data["usage"]["agent_calls"] == 0 and data["usage"]["tool_calls"] == 1
    files = req["files"]
    paths = [e["path"] for e in payload["evidence"]]
    assert expected <= set(paths) and len(paths) == len(set(paths))
    if mode == "full":
        assert set(paths) == set(files)
    elif name.startswith(("held-", "train-")):
        assert set(paths[:2]) == expected
    for item in payload["evidence"]:
        text = item.get("text")
        if text is None:
            text = "".join(c["text"] * c.get("repeat", 1) for c in item["chunks"])
        assert text == files[item["path"]] and item["first"] == 1
        assert item["last"] == len(text.splitlines())
    assert set(files) == {x["path"] for x in data["sources"]}
    for source in data["sources"]:
        assert sha(files[source["path"]].encode()) == source["sha256"]
        if source["path"] not in paths:
            assert source["reason"] == "unrelated_optional" and source["path"] in req["optional"]
    body = data["context"].encode()
    assert data["context_sha256"] == sha(body)
    assert data["usage"]["context_bytes"] == data["input_token_upper_bound"] == len(body)
    assert data["window_tokens"] >= len(body) + data["reserved_output"]


def exchange(child, wire):
    start = time.perf_counter_ns()
    child.stdin.write(wire)
    child.stdin.flush()
    reply = child.stdout.readline()
    ms = elapsed(start)
    obj = json.loads(reply)
    assert obj["id"] == 9 and not obj["result"]["isError"], obj
    return ms, reply, json.loads(obj["result"]["content"][0]["text"])


def call(tool, args):
    return encode(dict(jsonrpc="2.0", id=9, method="tools/call",
                       params=dict(name=tool, arguments=args))) + b"\n"


def mode_run(child, mode, samples, encoders):
    fixtures = list(cases())
    frames = []
    records = {}
    for name, req, expected in fixtures:
        frame = call("nisaba_context", dict(req, mode=mode))
        _, reply, data = exchange(child, frame)
        check(name, req, expected, mode, data)
        frames.append((name, frame, sha(reply)))
        row = dict(input_frame_bytes=len(frame), reply_bytes=len(reply),
                   context_bytes=len(data["context"].encode()), omitted=data["omitted_files"],
                   folded_lines=sum(r["folded_lines"] for r in data["sources"]))
        for key, enc in encoders.items():
            row[key] = len(enc.encode_ordinary(data["context"]))
            row[key + "_reply"] = len(enc.encode_ordinary(reply.decode()))
            assert row[key] <= data["input_token_upper_bound"]
        records[name] = row
    ms_samples = []
    cpu, _ = counters(child)
    for _ in range(samples):
        for name, frame, expected in frames:
            ms, reply, _ = exchange(child, frame)
            assert sha(reply) == expected, name
            ms_samples.append(ms)
    stop, rss = counters(child)
    totals = {k: sum(v[k] for v in records.values()) for k in next(iter(records.values()))}
    return dict(cases=records, total=totals, latency_ms=stats(ms_samples), cpu_ms=stop-cpu,
                cumulative_peak_rss_bytes=rss, samples_ms=ms_samples)


def main(exe):
    import tiktoken
    cache = Path(os.environ["TIKTOKEN_CACHE_DIR"])
    for name, digest in VOCAB.items():
        assert sha((cache / name).read_bytes()) == digest
    encoders = {name: tiktoken.get_encoding(name) for name in ("cl100k_base", "o200k_base")}
    report = dict(exe=sha(exe.read_bytes()), tiktoken=tiktoken.__version__, provider_usage=None,
                  fixtures_sha256=sha(Path(__file__).with_name("context_cases.py").read_bytes()))
    # Security tools use TEMP independently. Keep both protected roots observable.
    with tempfile.TemporaryDirectory() as temp:
        folder, profile = Path(temp) / "project", Path(temp) / "profile"
        folder.mkdir()
        profile.mkdir()
        env = dict(os.environ, LOCALAPPDATA=str(profile), TMP=temp, TEMP=temp)
        start = time.perf_counter_ns()
        with subprocess.Popen([*command(exe), "mcp", "--stdio", "--context"], env=env, cwd=folder,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
            report["create_ms"] = elapsed(start)
            timer = threading.Timer(90, child.kill)
            timer.start()
            try:
                send(child, HANDSHAKE[0])
                send(child, HANDSHAKE[1])
                tools = send(child, HANDSHAKE[2])["tools"]
                assert len(tools) == 6 and any(t["name"] == "nisaba_context" for t in tools)
                report["ready_ms"] = elapsed(start)
                small = call("nisaba_doctor", {})
                report["doctor_roundtrip_ms"] = stats([exchange(child, small)[0] for _ in range(100)])
                for mode in ("full", "select"):
                    report[mode] = mode_run(child, mode, 20, encoders)
                child.stdin.close()
                assert child.wait(5) == 0 and not child.stderr.read() and not child.stdout.read()
            finally:
                timer.cancel()
        assert not list(folder.iterdir()) and not list(profile.iterdir())
    for key in ("context_bytes", "cl100k_base", "o200k_base", "reply_bytes"):
        assert report["select"]["total"][key] < report["full"]["total"][key]
    return report


if __name__ == "__main__":
    exe, output = [Path(x).resolve() for x in sys.argv[1:]]
    results = main(exe)
    with output.open("x", encoding="utf8") as f:
        json.dump(results, f, indent=2)
    for mode in ("full", "select"):
        print(mode, {k: v for k, v in results[mode].items() if k not in ("cases", "samples_ms")})
