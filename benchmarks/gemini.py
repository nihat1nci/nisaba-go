"""Real Gemini CLI discovery plus direct stdio scenarios. No API key or prompt."""
import json
from pathlib import Path
import subprocess
import sys
import time

assert __debug__
sys.path.insert(0, str(Path(__file__).resolve().parent))
from codex import env_for, sha
from context_cases import BASE
from host_cases import check_stdio, connected
from startup import command

NAME = "nisaba-v2"
SKILL = "nisaba-maestro"


def test(exe, node, gemini, pwsh, package, base, extension):
    base.mkdir()
    root = base / "Örnek 日本"
    root.mkdir()
    env = env_for(base, root)
    home = Path(env["HOME"]) / ".gemini"
    home.mkdir()
    trust = home / "trustedFolders.json"
    env.update(GEMINI_CLI_HOME=env["HOME"], GEMINI_CLI_TRUSTED_FOLDERS_PATH=str(trust),
               NO_COLOR="1", CI="true")
    profile = home / "settings.json"
    profile.write_text(json.dumps({"general":{"enableAutoUpdate":False,"enableAutoUpdateNotification":False},
                                  "telemetry":{"enabled":False},"privacy":{"usageStatisticsEnabled":False}}))
    adapter = package / "integrations/gemini"
    source = adapter / NAME
    cfg = root / ".gemini/settings.json"
    skill = cfg.parent / "skills" / SKILL / "SKILL.md"
    cfg.parent.mkdir()
    (root / "cart.py").write_text(BASE["cart.py"], encoding="utf8")
    original = b'{\r\n  "general": {"vimMode":false},"tools":{"exclude":["run_shell_command"]}\r\n}\r\n'
    cfg.write_bytes(original)

    def run(args, data=None, fail=False, cwd=root):
        raw = b"" if data is None else json.dumps(data).encode()
        r = subprocess.run(args,input=raw,cwd=cwd,env=env,capture_output=True,timeout=45)
        if bool(r.returncode)!=fail:
            raise AssertionError((Path(args[0]).name,r.returncode,r.stderr.decode(errors="replace")[:280],
                                  r.stdout.decode(errors="replace")[-190:]))
        return r

    def cli(*args):
        result=run([node,gemini,*args])
        # This CLI sends the MCP inventory to stderr, and skills to stdout.
        return (result.stdout+b"\n"+result.stderr).decode("utf8").strip()

    def core(args,data,fail=False,project=root):
        r=run([*command(exe),*args,"--workspace",project],data,fail,project)
        return json.loads(r.stderr if fail else r.stdout)

    layout=["-Extension"] if extension else []
    flags=layout+["-Repository","-SharedMemory" if extension else "-Memory"]

    def install(action, switches=flags, fail=False):
        r=run([pwsh,"-NoProfile","-NonInteractive","-File",adapter/"Install-Nisaba.ps1",
               "-Workspace",root,"-Runtime",exe,"-Action",action,*switches],fail=fail)
        return None if fail else json.loads(r.stdout)

    run(["git","init","-q","-b","main"])
    version=cli("--version").splitlines()[0]
    assert version=="0.74.1",version
    report=dict(version=version,extension=extension,model_turns=0)
    rules={str(root):"DO_NOT_TRUST",str(source):"TRUST_FOLDER"}
    trust.write_text(json.dumps(rules))
    if extension:
        assert "successfully validated" in cli("extensions","validate",source)
        # Only the audited two-file test extension in the temporary account.
        assert {f.relative_to(source).as_posix() for f in source.rglob("*") if f.is_file()}=={
            "gemini-extension.json","skills/nisaba-maestro/SKILL.md"}
        # The CLI may trust the directory where installation runs. Use only the reviewed source.
        run([node,gemini,"extensions","install",source,"--consent"],cwd=source)
        assert json.loads(trust.read_bytes())[str(root)]=="DO_NOT_TRUST"
        inventory=cli("extensions","list")
        assert "nisaba-v2 (0.1.0)" in inventory and SKILL in inventory, inventory[:180]
        report["extension_version"]="0.1.0"
    trusted_before=trust.read_bytes() if trust.exists() else None
    profile_before=profile.read_bytes()
    plan=install("Preview",layout)
    assert plan["status"]=="preview" and plan["change"]["addProjectSkill"]!=extension
    assert not Path(plan["backup"]).exists() and cfg.read_bytes()==original
    if not extension:
        for content in (b"{",b'{"mcpServers":[]}',b'{"mcpServers":{"Nisaba_v2":{}}}',
                        b'{"mcpServers":{},"mcpServers":{}}'):
            cfg.write_bytes(content)
            install("Apply",fail=True)
            assert cfg.read_bytes()==content and not skill.exists()
        cfg.write_bytes(original)
        alias=root/".agents/skills/nisaba-maestro/SKILL.md"
        alias.parent.mkdir(parents=True)
        alias.write_bytes(b"fixture")
        install("Apply",fail=True)
        assert alias.read_bytes()==b"fixture" and cfg.read_bytes()==original
        alias.unlink()
        install("Apply",["-Memory","-SharedMemory"],True)
        report["config_conflicts"]=6
    first=install("Apply",layout)
    assert first["status"]=="installed" and first["start_ms"]<2000
    assert install("Apply",layout)["status"]=="present"
    minimal=cfg.read_bytes()
    assert json.loads(minimal)["mcpServers"]["nisaba_v2"]["args"]==command(exe)[1:]+[
        "mcp","--stdio","--workspace",str(root),"--context"]
    assert install("PreviewUpgrade")["status"]=="preview" and cfg.read_bytes()==minimal
    upgrade=install("Upgrade")
    assert upgrade["status"]=="upgraded" and install("Upgrade")["status"]=="present"
    report.update(setup_ms=first["start_ms"],upgrade_ms=upgrade["start_ms"],idempotent=True)
    assert skill.is_file()!=extension and profile.read_bytes()==profile_before
    assert (trust.read_bytes() if trust.exists() else None)==trusted_before
    assert (Path(plan["backup"])/(sha(original)+".bak")).read_bytes()==original
    managed=cfg.read_bytes()
    merged=json.loads(managed)
    server=merged.pop("mcpServers")["nisaba_v2"]
    assert merged==json.loads(original)
    namespace="codex-local" if extension else "gemini-local"
    assert server=={"command":command(exe)[0],"args":command(exe)[1:]+["mcp","--stdio",
            "--workspace",str(root),"--context","--memory-host",namespace,"--repo"]}
    report["memory_namespace"]=namespace
    untrusted=cli("mcp","list")
    assert not any("nisaba_v2" in line and "Connected" in line for line in untrusted.splitlines()),untrusted[:150]
    # Synthetic workspace only. Neither installer nor extension makes a trust decision.
    trust.write_text(json.dumps({str(root):"TRUST_FOLDER",str(source):"TRUST_FOLDER"}))
    if extension:
        cli("extensions","disable",NAME,"--scope","workspace")
        assert "Enabled (Workspace): false" in cli("extensions","list")
        cli("extensions","enable",NAME,"--scope","workspace")
        report["disabled_enabled"]=True
    listing=cli("skills","list","--all")
    found=[line.strip() for line in listing.splitlines() if line.startswith(SKILL+" ")]
    assert len(found)==1 and "[Enabled]" in found[0], [l[:95] for l in listing.splitlines() if SKILL in l]
    report["skill"]=found[0]
    t=time.perf_counter()
    status=cli("mcp","list")
    report["cli_list_ms"]=round(1000*(time.perf_counter()-t),3)
    assert any("nisaba_v2" in l and "Connected" in l for l in status.splitlines()),status[-150:]
    report["real_client"]=["untrusted_not_connected","trusted_connected"]
    report["trust_preserved"]=True
    check_stdio(server,root,env,report,core,namespace,extension,"gemini_cli","m10")
    with connected(server,root,env,report) as (call,child):
        notes=call("memory",{"op":"read"})["data"]["notes"]
        assert len(notes)==1 and "Synthetic m10 scope check" in str(notes)
        report["memory_across_sessions"]=True
        # Cancel a real read while it is in flight. The next response must be the ping.
        batch=[dict(jsonrpc="2.0",id=41,method="tools/call",params=dict(name="nisaba_memory",arguments={"op":"read"})),
               dict(jsonrpc="2.0",method="notifications/cancelled",params={"requestId":41}),
               dict(jsonrpc="2.0",id=42,method="ping")]
        child.stdin.write(b"".join(json.dumps(m).encode()+b"\n" for m in batch))
        child.stdin.flush()
        pong=json.loads(child.stdout.readline())
        assert pong["id"]==42 and "result" in pong
        assert call("doctor",{})["ready"]
        report["cancelled_read_and_ping"]=True
    cfg.write_bytes(managed+b" ")
    install("Upgrade",fail=True)
    install("Uninstall",fail=True)
    assert cfg.read_bytes()==managed+b" "
    cfg.write_bytes(managed)
    assert install("PreviewUninstall")["status"]=="preview" and cfg.read_bytes()==managed
    assert install("Uninstall")["status"]=="removed" and install("Uninstall")["status"]=="absent"
    assert cfg.read_bytes()==original and not skill.exists()
    if extension:
        cli("extensions","uninstall",NAME)
        assert NAME not in cli("extensions","list")
    assert SKILL not in cli("skills","list","--all") and "nisaba_v2" not in cli("mcp","list")
    report.update(removed=True,preserved=True,edits_protected=True)
    return report


if __name__=="__main__":
    runtime,node,gemini,pwsh,package,out=map(Path,sys.argv[1:])
    out.mkdir()
    for mode in ("project","extension"):
        result=test(runtime,node,gemini,pwsh,package,out/mode,mode=="extension")
        (out/(mode+".json")).write_text(json.dumps(result,indent=2)+"\n",encoding="utf8")
        print(mode,result["version"],result["skill"],result["cli_list_ms"],flush=True)
