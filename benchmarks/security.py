"""Local defensive regressions from NEE f1b786ca tests/test_mcp.py and test_hardening.py.
Synthetic state only. Copies a previously verified kit, never edits an installation.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading

assert __debug__
sys.path.insert(0, str(Path(__file__).resolve().parent))
from startup import HANDSHAKE, command, send
from ablation import HOST, encode
from context import counters

kit, output = map(Path, sys.argv[1:])
with tempfile.TemporaryDirectory() as tmp:
    base = Path(tmp)
    root = base/"project"
    profile = base/"profile"
    root.mkdir()
    profile.mkdir()
    copy = base/"copy"
    for name in ("nisaba.py","nisaba_native.pyd","memory/runtime.sha256"):
        (copy/name).parent.mkdir(exist_ok=True,parents=True)
        shutil.copyfile(kit/name,copy/name)
    helper = copy/"nisaba-hermes"
    shutil.copytree(kit/"nisaba-hermes",helper)
    env = {k:v for k,v in os.environ.items() if k.upper() in ("SYSTEMROOT","WINDIR","COMSPEC","OS")}
    env.update(LOCALAPPDATA=str(profile), USERPROFILE=str(base/"empty"), TEMP=tmp, TMP=tmp,
               PATH=os.environ["SystemRoot"]+"/System32", HTTP_PROXY="http://127.0.0.1:1", HTTPS_PROXY="http://127.0.0.1:1")
    # Check isolation in the actual shipped interpreter, independent of the read trace.
    probe = ("import hashlib, http.client as client, sys; "
             "assert sys.flags.isolated and sys.flags.no_site; "
             "data = client.__loader__.get_data(client.__file__); "
             "assert hashlib.sha256(data).hexdigest() == '3b84db73b3554288c19dde9d73df2fb92803e68af6b4357e99c70ed4097aa44a'")
    subprocess.run([helper/"python.exe","-I","-S","-B","-c",probe],cwd=root,env=env,check=True,timeout=10)
    # Neither TMP nor TEMP supplied by the host is a usable directory.
    blocked = base / "unusable-build-temp"
    blocked.write_bytes(b"sentinel")
    env.update(TMP=str(blocked), TEMP=str(blocked))
    marker = "M12_SYNTHETIC_PRIVATE"
    start = [*command(copy/"nisaba.py"),"mcp","--stdio","--memory-host",HOST,"--context","--repo"]
    with subprocess.Popen(start,cwd=root,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE) as child:
        guard = threading.Timer(30,child.kill)
        guard.start()
        try:
            for req in HANDSHAKE:
                send(child,req)
            def call(tool,data,deny=False):
                packet=dict(jsonrpc="2.0",id=4,method="tools/call",params=dict(name="nisaba_"+tool, arguments=data))
                answer=send(child,packet)
                assert marker not in str(answer) and bool(answer.get("isError"))==deny
                if not deny:
                    return json.loads(answer["content"][0]["text"])

            for wire in [b"{", b'{"jsonrpc":"2.0","id":2,"method":"'+marker.encode()+b'","method":"initialize"}']:
                child.stdin.write(wire+b"\n")
                child.stdin.flush()
                msg = json.loads(child.stdout.readline())
                assert "error" in msg and marker not in str(msg)
            doctor=call("doctor",{})
            assert doctor["ready"] and not doctor["network"] and not doctor["telemetry"]
            call("memory",dict(op="add",text=marker,kind="fact",days=1,session="test"),True)
            call("memory",dict(op="read",host=marker),True)
            call("repo",dict(op="scan",query="index",workspace=marker),True)
            call("context",dict(prefer_symbols=marker),True)
            assert call("memory",dict(op="read"))["data"]["notes"]==[]
            assert not list(profile.iterdir())
            temp = profile / "Temp"
            temp.write_bytes(b"occupied")
            call("memory",dict(op="read"),True)
            assert temp.read_bytes() == b"occupied"
            temp.unlink()
            temp.mkdir()
            assert call("memory",dict(op="read"))["data"]["notes"]==[]
            assert not list(temp.iterdir()) and blocked.read_bytes() == b"sentinel"
            temp.rmdir()
            # Same byte length and mtime. Only a data-only license copy changes.
            note=helper/"LICENSE.yaml"
            initial=note.read_bytes()
            stamp=note.stat()
            try:
                note.write_bytes(bytes([initial[0]^1])+initial[1:])
                os.utime(note,ns=(stamp.st_atime_ns,stamp.st_mtime_ns))
                call("memory",dict(op="read"),True)
            finally:
                note.write_bytes(initial)
            assert call("memory",dict(op="read"))["data"]["notes"]==[]
            child.stdin.close()
            assert child.wait(5)==0 and not child.stderr.read() and not child.stdout.read()
        finally:
            guard.cancel()
    assert not list(root.iterdir()) and not list(profile.iterdir())
    # Collect the standalone helper's working set separately. No import trace is persisted.
    home=base/"helper"
    home.mkdir()
    env.update(TEMP=str(home),TMP=str(home))
    header=dict(protocol=1,scope="a"*64,approved=False,task={"op":"read","kind":"fact"})
    with subprocess.Popen([helper/"python.exe","-I","-S","-B","-X","utf8","-X","importtime","-m","nisaba_bridge"],
                          cwd=helper,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE) as proc:
        data, trace=proc.communicate(encode(header)+b"\n\n",timeout=10)
        assert not proc.returncode and json.loads(data.splitlines()[0])["ok"]
        modules={s.split(b"|")[-1].strip() for s in trace.splitlines() if s.startswith(b"import time:")}
        assert b"tools.memory_tool" in modules and not {b"http.client",b"asyncio",b"sqlite3"} & modules
        cpu, rss=counters(proc)
    with output.open("x", encoding="utf8") as f:
        json.dump(dict(malformed=2,refused=5,host_temp_ignored=True,invalid_local_temp_refused=True,marker_echo=False,profile_writes=0,connected_tamper_rejected=True,
                       restored=True,verified_psf_backport=True,empty_read_imports=sorted(m.decode() for m in modules),
                       helper_cpu_ms=cpu,helper_peak_rss_bytes=rss),f,indent=2)
    print("guards OK",cpu,rss)
