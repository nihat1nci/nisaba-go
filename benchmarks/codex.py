"""M08 local Codex smoke. NEE f1b786ca tools/check_hosts.py, tests/test_codex.py
and tests/test_mcp.py (Apache-2.0). No account, provider turn or user project."""
import hashlib, json, os, sys, subprocess, time, threading, tomllib, zipfile
from contextlib import closing
from pathlib import Path

def env_for(base, root):
    home=base/"codex"
    home.mkdir(exist_ok=True)
    for d in ("profile","local","roaming","temp"):
        (base/d).mkdir(exist_ok=True)
    env={k:v for k,v in os.environ.items() if k.upper() in ("SYSTEMROOT","WINDIR","COMSPEC","PATH","PATHEXT","NUMBER_OF_PROCESSORS","PROCESSOR_ARCHITECTURE","OS")}
    env.update(CODEX_HOME=str(home),USERPROFILE=str(base/"profile"),HOME=str(base/"profile"),
               LOCALAPPDATA=str(base/"local"),APPDATA=str(base/"roaming"),TEMP=str(base/"temp"),TMP=str(base/"temp"),
               GIT_CONFIG_NOSYSTEM="1",GIT_CONFIG_GLOBAL=os.devnull,GIT_TERMINAL_PROMPT="0",
               HTTP_PROXY="http://127.0.0.1:1",HTTPS_PROXY="http://127.0.0.1:1",NO_PROXY="localhost,127.0.0.1")
    (home/"config.toml").write_text('[analytics]\nenabled = false\n[feedback]\nenabled = false\n[projects.'+json.dumps(str(root),ensure_ascii=False)+']\ntrust_level = "trusted"\n',encoding="utf8")
    return env

assert __debug__
sys.path.insert(0, str(Path(__file__).resolve().parent))
from context_cases import BASE
from host_cases import exercise_tools
from startup import command

class Host:
    def __init__(self, codex, root, env, *, options=()):
        self.p=subprocess.Popen([codex,"app-server","--listen","stdio://",*options],env=env,cwd=root,
               stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
        self.i=0
        self.timer=threading.Timer(65,self.p.kill)
        self.timer.start()
        self.events=[]

    def call(self,method,**params):
        reply=self.rpc(method,**params)
        if reply is None:return
        if "error" in reply:
            raise RuntimeError((method,reply["error"]["code"],reply["error"]["message"][:150]))
        return reply["result"]

    def rpc(self,method,**params):
        assert method in {"initialize","initialized","thread/start","skills/list","mcpServerStatus/list","mcpServer/tool/call"}
        self.i+=1
        req=dict(method=method,params=params)
        if method!="initialized":req.update(id=self.i)
        self.p.stdin.write(json.dumps(req).encode()+b"\n")
        self.p.stdin.flush()
        if method=="initialized":return
        while True:
            line=self.p.stdout.readline()
            assert line,("host stopped",method,self.p.poll())
            r=json.loads(line)
            if r.get("method"):
                self.events.append(r["method"])
                if "id" in r:raise RuntimeError(("unexpected server request",r["method"]))
                continue
            assert r["id"]==self.i
            return r
    def start(self):
        self.call("initialize",clientInfo={"name":"nisaba_local_check","title":"Nisaba local check","version":"0.1.0"},capabilities={"experimentalApi":True})
        self.call("initialized")
    def close(self):
        self.p.stdin.close()
        try:self.p.wait(6)
        except subprocess.TimeoutExpired:
            self.p.kill()
            self.p.wait()
        self.timer.cancel()


def sha(data):
    return hashlib.sha256(data).hexdigest()


def stage(package, folder):
    folder.mkdir()
    with zipfile.ZipFile(package) as z:
        assert z.testzip() is None
        for item in z.infolist():
            path = folder / item.filename
            assert path.resolve().is_relative_to(folder) and not path.exists()
            assert item.file_size<256000 and (item.filename=="LICENSE" or path.suffix in {".json",".ps1",".md",".yaml"})
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as f:
                f.write(z.read(item))


def exercise(codex, pwsh, exe, base, package, plugin):
    # Only a new disposable home may be used for the fixture's trust decision.
    base.mkdir()
    bundle=base/"Nisaba ZIP"
    stage(package,bundle)
    root=base/"Örnek 日本"
    root.mkdir()
    env=env_for(base, root)
    assert not ({"OPENAI_API_KEY","CODEX_API_KEY","GH_TOKEN"} & env.keys())
    def run(args, data=None, fail=False):
        raw=None if data is None else json.dumps(data,ensure_ascii=False).encode()
        r=subprocess.run(args,input=raw,capture_output=True,env=env,cwd=root,timeout=35)
        if bool(r.returncode)!=fail:
            raise AssertionError((Path(args[0]).name, r.returncode,r.stderr.decode(errors="replace")[:350]))
        return r
    def cli(*args):
        return run([codex,*args]).stdout
    def core(args,data,fail=False):
        r=run([*command(exe),*args,"--workspace",root],data,fail=fail)
        return json.loads(r.stderr if fail else r.stdout)
    def install(action,fail=False,binary=exe):
        args=[pwsh,"-NoProfile","-NonInteractive","-File",bundle/"Install-Nisaba.ps1",
              "-Workspace",root,"-Action",action,"-Runtime",binary,"-Memory","-Repository"]
        if plugin:
            args.append("-Plugin")
        result=run(args,fail=fail)
        if not fail:
            return json.loads(result.stdout)
    run(["git","init","-q","-b","main"])
    sample_file=root/"cart.py"
    sample_file.write_text(BASE["cart.py"],encoding="utf8")
    cfg=root/".codex/config.toml"
    cfg.parent.mkdir()
    skill=root/".agents/skills/nisaba-v2/SKILL.md"
    sentinel=b'# keep unrelated settings\r\n[features]\r\n'
    cfg.write_bytes(sentinel)
    profile=Path(env["CODEX_HOME"])/"config.toml"
    if plugin:
        cli("plugin","marketplace","add",bundle)
        available=json.loads(cli("plugin","list","--available","--marketplace","nisaba-local","--json"))
        assert available["available"][0]["pluginId"]=="nisaba-v2@nisaba-local"
        row=json.loads(cli("plugin","add","nisaba-v2@nisaba-local","--json"))
        assert row["pluginId"]=="nisaba-v2@nisaba-local"
        assert Path(row["installedPath"]).is_relative_to(profile.parent)
    original=profile.read_bytes()
    pre=install("Preview")
    assert pre["status"]=="preview" and cfg.read_bytes()==sentinel and not skill.exists()
    assert not Path(pre["backup"]).exists()
    if not plugin:
        source=bundle/"plugins/nisaba-v2/skills/nisaba-v2/SKILL.md"
        original_skill=source.read_bytes()
        source.write_bytes(original_skill+b"extra")
        install("Apply",fail=True)
        assert cfg.read_bytes()==sentinel and not skill.exists()
        source.write_bytes(original_skill)
    fake=base/"nisaba.exe"
    fake.write_bytes(b"invalid")
    install("Apply",fail=True,binary=fake)
    assert cfg.read_bytes()==sentinel
    cfg.write_bytes(b"[mcp_servers.nisaba_v2]\n")
    install("Apply",fail=True)
    assert cfg.read_bytes()==b"[mcp_servers.nisaba_v2]\n"
    cfg.write_bytes(sentinel)
    first=install("Apply")
    assert first["status"]=="installed" and first["start_ms"]<2000
    assert (Path(pre["backup"])/(sha(sentinel)+".bak")).read_bytes()==sentinel
    file=cfg.read_bytes()
    assert file.startswith(sentinel)
    assert install("Apply")["status"]=="present" and cfg.read_bytes()==file
    assert profile.read_bytes()==original and skill.is_file()!=plugin
    server=tomllib.loads(file.decode())["mcp_servers"]["nisaba_v2"]
    assert server["command"]==command(exe)[0] and server["args"]==command(exe)[1:]+[
        "mcp","--stdio","--workspace",str(root),"--context","--memory-host","codex-local","--repo"]
    result=dict(plugin=plugin,preview=True,setup_ms=first["start_ms"],idempotent=True,
                rejects_wrong_binary=True,rejects_conflict=True,profile_unchanged=True)
    def skills(h):
        data=h.call("skills/list",cwds=[str(root)],forceReload=True)["data"]
        return [s for d in data for s in d["skills"] if "nisaba-v2" in s["name"] and s["enabled"]]
    def start(h):
        h.start()
        return h.call("thread/start",cwd=str(root),approvalPolicy="on-request",
                      sandbox="read-only",ephemeral=True)["thread"]["id"]
    def servers(h,tid):
        return [t for t in h.call("mcpServerStatus/list",threadId=tid,detail="toolsAndAuthOnly")["data"]
                if t["name"]=="nisaba_v2"]
    ticks=time.perf_counter
    before=ticks()
    with closing(Host(codex,root,env)) as h:
        tid=start(h)
        status=servers(h,tid)
        assert len(status)==1
        tools=status[0]["tools"]
        expected={"nisaba_"+k for k in ("plan","simulate","doctor","memory","repo","review","context","evaluate")}
        assert set(tools)==expected, (list(tools),h.events[:6])
        assert all(t["inputSchema"]["type"]=="object" for t in tools.values())
        result["tools"]=sorted(tools)
        def call(tool,data):
            resp=h.call("mcpServer/tool/call",threadId=tid,server="nisaba_v2",tool="nisaba_"+tool,arguments=data)
            assert not resp.get("isError"),(tool,str(resp["content"])[:150])
            return json.loads(resp["content"][0]["text"])
        result["host_through_tools_ms"]=round((ticks()-before)*1000,3)
        d=call("doctor",{})
        assert d["capabilities"]["hermes"]=="supported"
        assert d["ready"] and not d["network"] and not d["telemetry"]
        assert d["capabilities"]["maestro"]=="supported"
        result["host_through_doctor_ms"]=round((ticks()-before)*1000,3)
        assert result["host_through_doctor_ms"]<2000
        latency=[]
        for _ in range(20):
            start_time=ticks()
            assert call("doctor",{})["ready"]
            latency.append((ticks()-start_time)*1000)
        result["connected_doctor_ms"]=[round(t,3) for t in latency]
        found=skills(h)
        assert len(found)==1,[(s["name"],s["scope"]) for s in found]
        result["skill"]={k:found[0].get(k) for k in ("name","scope","pluginId")}
        assert bool(result["skill"]["pluginId"])==plugin,result["skill"]
        def reject_write(note):
            denied=h.call("mcpServer/tool/call",threadId=tid,server="nisaba_v2",tool="nisaba_memory",arguments=note)
            assert denied.get("isError")
        exercise_tools(call,core,reject_write,result,"codex-local","m08")
        assert not any(e.startswith("turn/") for e in h.events)
    if plugin:
        cfg.write_bytes(file+b'\n[plugins."nisaba-v2@nisaba-local"]\nenabled = false\n')
        with closing(Host(codex,root,env)) as h:
            h.start()
            assert not skills(h)
        result["disabled_checked"]=True
    cfg.write_bytes(file+b"# later edit\n")
    install("Uninstall",True)
    assert cfg.read_bytes()==file+b"# later edit\n"
    cfg.write_bytes(file)
    assert install("PreviewUninstall")["status"]=="preview" and cfg.read_bytes()==file
    assert install("Uninstall")["status"]=="removed"
    assert install("Uninstall")["status"]=="absent"
    assert cfg.read_bytes()==sentinel and not skill.exists()
    assert profile.read_bytes()==original
    if plugin:
        cli("plugin","remove","nisaba-v2@nisaba-local")
        cli("plugin","marketplace","remove","nisaba-local")
    with closing(Host(codex,root,env)) as h:
        tid=start(h)
        assert not servers(h,tid) and not skills(h)
    if not plugin:
        cfg.unlink()
        args=[pwsh,"-NoProfile","-NonInteractive","-File",bundle/"Install-Nisaba.ps1","-Workspace",root,"-Runtime",exe]
        run([*args,"-Action","Apply"])
        with closing(Host(codex,root,env)) as h:
            tid=start(h)
            names=set(servers(h,tid)[0]["tools"])
            assert names==expected-{"nisaba_memory","nisaba_repo"}
        run([*args,"-Action","Uninstall"])
        assert not cfg.exists() and not skill.exists()
        result["default_minimal"]=True
    result["removed"]=True
    return result


if __name__=="__main__":
    binary, codex, pwsh, package, out=map(Path,sys.argv[1:])
    assert sha(package.read_bytes())==package.with_suffix(".zip.sha256").read_text().split()[0]
    assert sha(binary.read_bytes()) in {"149a8e6551451feb85eecad994ed3ae4fb432f3306096b38a3663c020e010c3a",
                                        "bc3fb219c447aca00f3b3c7265dc70479c1b52af8bb28940e427a976ee3bd0cc",
                                        "c5a82a27c8413563a156646f2384b878b1406917b4d1349bb6af338e28023788"}
    out.mkdir()
    cases=[]
    for plugin in (False, True):
        case=exercise(codex,pwsh,binary,out/("native" if plugin else "project"),package,plugin)
        cases.append(case)
        print(case["skill"],case["host_through_doctor_ms"],case["removed"],flush=True)
    report=dict(sha256=sha(package.read_bytes()),runtime=sha(binary.read_bytes()),cases=cases,
                codex=subprocess.check_output([codex,"--version"]).decode().strip(),cloud="unverified",
                model_turns=0)
    (out/"smoke.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf8")
