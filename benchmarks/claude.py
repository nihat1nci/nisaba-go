"""M09. Real Claude Code CLI + real stdio tooling, no model turn or personal profile."""
import json
import os
from pathlib import Path
import subprocess
import sys
import time

assert __debug__
sys.path.insert(0, str(Path(__file__).resolve().parent))
from codex import env_for, sha
from context_cases import BASE
from host_cases import check_stdio
from startup import command

PLUGIN = "nisaba-v2@nisaba-local"
BINARY = "bc3fb219c447aca00f3b3c7265dc70479c1b52af8bb28940e427a976ee3bd0cc"


def exercise(exe, claude, pwsh, folder, base, plugin):
    base.mkdir()
    root = base / "Örnek 日本"
    root.mkdir()
    env = env_for(base, root)
    home = base / "claude"
    home.mkdir()
    env.update(CLAUDE_CONFIG_DIR=str(home), DISABLE_AUTOUPDATER="1", DISABLE_TELEMETRY="1",
               CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1", CLAUDE_CODE_GIT_BASH_PATH=os.environ["CLAUDE_CODE_GIT_BASH_PATH"])
    market = folder / "integrations/claude"
    unit = market / "plugins/nisaba-v2"
    skill = root / ".claude/skills/nisaba-v2/SKILL.md"
    cfg = root / ".mcp.json"
    settings = root / ".claude/settings.json"
    settings.parent.mkdir()
    existing = {"enabledPlugins":{"other@fixture":False},"env":{"FIXTURE_KEEP":"1"}}
    settings.write_text(json.dumps(existing), encoding="utf8")
    sentinel = b'{\r\n  "mcpServers": {"other":{"type":"stdio","command":"unused","args":[]}}\r\n}\r\n'
    cfg.write_bytes(sentinel)
    (root / "cart.py").write_text(BASE["cart.py"], encoding="utf8")
    profile = home / "settings.json"
    profile.write_text("{}", encoding="utf8")
    report = {"mode":"plugin" if plugin else "project", "model_turns":0}

    def run(args, data=None, fail=False, cwd=root):
        payload = None if data is None else json.dumps(data).encode()
        r = subprocess.run(args, input=payload, cwd=cwd, env=env, capture_output=True, timeout=45)
        if bool(r.returncode) != fail:
            raise AssertionError((Path(args[0]).name, r.returncode, r.stderr.decode(errors="replace")[:300],
                                  r.stdout.decode(errors="replace")[:250]))
        return r

    def cli(*args):
        return run([claude, *args]).stdout.decode("utf8").strip()

    def install(action, fail=False, flags=None, binary=exe):
        if flags is None:
            flags = ["-Repository", "-SharedMemory" if plugin else "-Memory"]
            if plugin:
                flags.append("-Plugin")
        result = run([pwsh, "-NoProfile", "-NonInteractive", "-File", market/"Install-Nisaba.ps1",
                      "-Workspace", root, "-Action", action, "-Runtime", binary, *flags], fail=fail)
        if not fail:
            return json.loads(result.stdout)

    def listed():
        return [r for r in json.loads(cli("plugin","list","--json")) if r["id"] == PLUGIN]

    def core(args, data, fail=False, project=root):
        r = run([*command(exe),*args,"--workspace",project], data, fail=fail, cwd=project)
        return json.loads(r.stderr if fail else r.stdout)

    run(["git","init","-q","-b","main"])
    report["client"] = cli("--version")
    if plugin:
        for path in (market,unit):
            valid = json.loads(cli("plugin","validate",path,"--strict","--json"))
            assert valid["success"] and not valid["manifest"]["warnings"]
        assert valid["provides"]["skills"] == ["nisaba-v2:maestro"]
        assert all(not valid["provides"][name] for name in ("hooks","agents","mcpServers"))
        cli("plugin","marketplace","add",market,"--scope","project")
        cli("plugin","install",PLUGIN,"--scope","project")
        info, = listed()
        assert info["enabled"] and info["scope"]=="project" and Path(info["projectPath"])==root
        assert info["version"]=="0.1.0" and Path(info["installPath"]).is_relative_to(home)
        details = cli("plugin","details",PLUGIN)
        assert "Skills (1)" in details and "maestro" in details
        report.update(plugin_version=info["version"],skills=valid["provides"]["skills"],scope=info["scope"])
        cli("plugin","disable",PLUGIN,"--scope","project")
        assert not listed()[0]["enabled"]
        cli("plugin","enable",PLUGIN,"--scope","project")
        assert listed()[0]["enabled"]
        report["disable_enable"]=True
    previous = settings.read_bytes()
    user = profile.read_bytes()
    pre = install("Preview")
    assert pre["status"]=="preview" and pre["change"]["addProjectSkill"]!=plugin
    assert cfg.read_bytes()==sentinel and not skill.exists() and not Path(pre["backup"]).exists()
    if not plugin:
        for invalid in (b"{",b'{"mcpServers":[]}',b'{"mcpServers":{},"mcpServers":{}}',
                        b'{"mcpServers":{"nisaba_v2":{}}}',b'{"mcpServers":{"a":{},"A":{}}}'):
            cfg.write_bytes(invalid)
            install("Apply", True)
            assert cfg.read_bytes()==invalid and not skill.exists()
        cfg.write_bytes(sentinel)
        skill.parent.mkdir(parents=True)
        skill.write_text("owned", encoding="utf8")
        install("Apply", True)
        assert skill.read_bytes()==b"owned"
        skill.unlink()
        install("Apply",True,["-Memory","-SharedMemory"])
        bad = base/"nisaba.exe"
        bad.write_bytes(b"invalid")
        install("Apply",True,binary=bad)
        assert cfg.read_bytes()==sentinel and not skill.exists()
        report["rejected_invalid_cases"]=8
    first = install("Apply")
    assert first["status"]=="installed" and first["start_ms"]<2000
    report["setup_ms"]=first["start_ms"]
    assert (Path(pre["backup"])/(sha(sentinel)+".bak")).read_bytes()==sentinel
    managed = cfg.read_bytes()
    assert install("Apply")["status"]=="present" and cfg.read_bytes()==managed
    assert settings.read_bytes()==previous and profile.read_bytes()==user
    assert skill.is_file()!=plugin
    if not plugin:
        assert skill.read_bytes()==(unit/"skills/maestro/SKILL.md").read_bytes()
    servers = json.loads(managed)["mcpServers"]
    assert servers["other"]==json.loads(sentinel)["mcpServers"]["other"]
    server = servers["nisaba_v2"]
    namespace = "codex-local" if plugin else "claude-local"
    assert server=={"type":"stdio","command":command(exe)[0],"args":command(exe)[1:]+["mcp","--stdio","--workspace",str(root),
            "--context","--memory-host",namespace,"--repo"]}
    report["memory_namespace"]=namespace
    # Only this isolated user's synthetic fixture approves one named server. No project self-approval.
    assert "Pending approval" in cli("mcp","get","nisaba_v2")
    profile.write_text('{"disabledMcpjsonServers":["nisaba_v2"]}',encoding="utf8")
    assert "Rejected" in cli("mcp","get","nisaba_v2")
    profile.write_text('{"enabledMcpjsonServers":["nisaba_v2"]}',encoding="utf8")
    begin=time.perf_counter()
    status=cli("mcp","get","nisaba_v2")
    report["client_get_ms"]=round((time.perf_counter()-begin)*1000,3)
    assert "Connected" in status, status[:200]
    report["real_client"]=["pending","rejected","connected"]
    profile.write_bytes(user)
    # CLI health check above. The version tested has no offline 'mcp call' command.
    # Run the exact approved argument vector against the same real server independently.
    check_stdio(server,root,env,report,core,namespace,plugin,"claude_code","m09")
    cfg.write_bytes(managed+b" ")
    install("Uninstall",True)
    assert cfg.read_bytes()==managed+b" "
    cfg.write_bytes(managed)
    assert install("PreviewUninstall")["status"]=="preview" and cfg.read_bytes()==managed
    assert install("Uninstall")["status"]=="removed"
    assert install("Uninstall")["status"]=="absent" and cfg.read_bytes()==sentinel and not skill.exists()
    assert settings.read_bytes()==previous and profile.read_bytes()==user
    if plugin:
        cli("plugin","uninstall",PLUGIN,"--scope","project")
        assert not listed()
        cli("plugin","marketplace","remove","nisaba-local","--scope","project")
    else:
        cfg.unlink()
        assert install("Apply",flags=[])["status"]=="installed"
        assert json.loads(cfg.read_bytes())["mcpServers"]["nisaba_v2"]["args"]==command(exe)[1:]+["mcp","--stdio","--workspace",str(root),"--context"]
        assert install("Uninstall",flags=[])["status"]=="removed" and not cfg.exists()
    after=json.loads(settings.read_bytes())
    assert after["env"]==existing["env"] and after["enabledPlugins"]==existing["enabledPlugins"]
    assert "nisaba-local" not in after.get("extraKnownMarketplaces",{})
    report.update(preserved=True,removed=True,edits_protected=True)
    return report


if __name__=="__main__":
    binary,client,shell,bundle,out=map(Path,sys.argv[1:])
    assert sha(binary.read_bytes()) in {BINARY,"c5a82a27c8413563a156646f2384b878b1406917b4d1349bb6af338e28023788"}
    out.mkdir()
    for mode in ("project","native"):
        data=exercise(binary,client,shell,bundle,out/mode,mode=="native")
        (out/(mode+".json")).write_text(json.dumps(data,indent=2)+"\n",encoding="utf8")
        print(mode,data["client"],data["real_client"],data["client_get_ms"],flush=True)
