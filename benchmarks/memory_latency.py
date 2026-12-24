"""Windows M13 paired cost of an explicit memory read with actual, isolated workers."""
import ctypes
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile
import threading
import time

assert __debug__
sys.path.insert(0, str(Path(__file__).resolve().parent))
from ablation import encode, HOST, seed, QUERY
from baseline import stats, SEED, sha
from context import counters
from startup import command, HANDSHAKE, send, elapsed

# Account for CPU in child workers without inspecting any process outside this job.
class Times(ctypes.Structure):
    _fields_ = [(n, ctypes.c_longlong) for n in ("user","kernel","u","k")] + [
        (n, w.DWORD) for n in ("faults","processes","active","terminated")]


api = ctypes.WinDLL("kernel32", use_last_error=True)
api.CreateJobObjectW.argtypes = [w.LPVOID, w.LPCWSTR]
api.CreateJobObjectW.restype = w.HANDLE
api.AssignProcessToJobObject.argtypes = [w.HANDLE, w.HANDLE]
api.QueryInformationJobObject.argtypes = [w.HANDLE, ctypes.c_int, w.LPVOID, w.DWORD, w.LPVOID]
api.CloseHandle.argtypes = [w.HANDLE]


def accounting(job):
    data = Times()
    assert api.QueryInformationJobObject(job, 1, ctypes.byref(data), ctypes.sizeof(data), None)
    return data.processes, data.active, (data.user+data.kernel)/10000


def run(exe, root, env):
    args = [*command(exe), "mcp", "--stdio", "--memory-host", HOST]
    job = api.CreateJobObjectW(None, None)
    assert job
    try:
        with subprocess.Popen(args, cwd=root, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as child:
            timer = threading.Timer(15, child.kill)
            timer.start()
            try:
                assert api.AssignProcessToJobObject(job, int(child._handle))
                for msg in HANDSHAKE:
                    send(child, msg)
                count, alive, cpu = accounting(job)
                assert alive == count == 1
                rows = []
                for i in range(2):
                    packet = dict(id=i+8, jsonrpc="2.0", method="tools/call",
                                  params=dict(name="nisaba_memory", arguments=dict(op="read", kind="fact", revision="r1")))
                    start = time.perf_counter_ns()
                    response = send(child, packet)
                    wall = elapsed(start)
                    end, alive, total = accounting(job)
                    assert alive == 1 and end == count+1 and not response["isError"]
                    notes = json.loads(response["content"][0]["text"])
                    assert notes["trust"]=="untrusted_data" and [n["text"] for n in notes["data"]["notes"]]==[QUERY+" symbols"]
                    rows.append(dict(wall_ms=wall, cpu_with_child_ms=total-cpu, worker_count=end-count,
                                     parent_peak_rss=counters(child)[1], response_sha256=sha(encode(notes))))
                    count, cpu = end, total
                child.stdin.close()
                assert not child.wait(5) and not child.stderr.read() and not child.stdout.read()
                assert accounting(job)[1] == 0
                return rows
            finally:
                timer.cancel()
    finally:
        api.CloseHandle(job)


def main(old, new, out):
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        for name in ("local","home","project"):
            (folder/name).mkdir()
        project = folder/"project"
        env = {k:v for k,v in os.environ.items() if k.upper() in ("SYSTEMROOT","WINDIR","COMSPEC","PATH","OS")}
        env.update(LOCALAPPDATA=str(folder/"local"), TEMP=tmp, TMP=tmp, USERPROFILE=str(folder/"home"))
        prep = seed(old, project, env)
        def state_hashes():
            return {p:sha(p.read_bytes()) for p in (folder/"local").rglob("state.json")}
        digest = state_hashes()
        assert len(digest) == 2  # skill index and approved notes have separate scopes
        order = [0,1]*10
        random.Random(SEED).shuffle(order)
        trials = []
        for first in order:
            pair = {}
            for idx in [first,1-first]:
                pair[("M11","M13")[idx]] = run((old,new)[idx],project,env)
                assert state_hashes() == digest
            assert len({s["response_sha256"] for arm in pair.values() for s in arm})==1
            trials.append(pair)
        assert not list(project.iterdir())
        result = {}
        for i, phase in enumerate(("first","repeat")):
            result[phase] = {k:{metric:stats([t[k][i][metric] for t in trials])
                                 for metric in ("wall_ms","cpu_with_child_ms","parent_peak_rss")} for k in ("M11","M13")}
            result[phase]["faster_pairs"] = sum(t["M13"][i]["wall_ms"]<t["M11"][i]["wall_ms"] for t in trials)
        with out.open("x", encoding="utf8") as f:
            json.dump(dict(summary=result, trials=trials, setup=prep), f, indent=2)
        print(json.dumps(result))


if __name__=="__main__":
    main(*(Path(s).resolve() for s in sys.argv[1:]))
