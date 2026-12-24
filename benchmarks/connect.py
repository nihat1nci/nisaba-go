"""Run the checkout installer on synthetic data only. Windows, Python 3.12+."""
import json
from pathlib import Path
import subprocess
import sys
import tomllib

assert __debug__
repo = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(repo / "benchmarks"))
from codex import env_for
from context_cases import BASE
from host_cases import connected, exercise_tools
from startup import command


def run(archive, base, powershell, plugin):
    base.mkdir(parents=True, exist_ok=False)
    root = base / "Sample Project"
    root.mkdir()
    env = env_for(base, root)
    kit = base / "local/NisabaKits/v2.0.0-rc.2"
    setup = repo / "Connect-Nisaba.ps1"
    files = {
        "codex": (".codex/config.toml", ".agents/skills/nisaba-v2/SKILL.md"),
        "claude": (".mcp.json", ".claude/skills/nisaba-v2/SKILL.md"),
        "gemini": (".gemini/settings.json", ".gemini/skills/nisaba-maestro/SKILL.md"),
    }

    def install(client, answer="YES", invalid=False, source=archive):
        args = [powershell, "-NoProfile", "-File", setup, "-Client", client,
                "-Workspace", root, "-Memory", "-Repository", "-Archive", source]
        if plugin:
            args.append("-Plugin")
        r = subprocess.run(args, cwd=base, env=env, input=(answer + "\n").encode(),
                           capture_output=True, timeout=120)
        if bool(r.returncode) != invalid:
            raise AssertionError((r.returncode, r.stderr[:400], r.stdout[-150:]))
        return r.stderr if invalid else r.stdout

    bad = base / "wrong.zip"
    bad.write_bytes(b"invalid")
    assert b"Unexpected RC2 ZIP" in install("codex", invalid=True, source=bad)
    assert not kit.exists()
    assert b"cancelled" in install("codex", answer="NO")
    assert not list(root.iterdir()) and not (base / "local/Programs/Nisaba").exists()
    (root / "cart.py").write_text(BASE["cart.py"], encoding="utf8")
    report = {"plugin": plugin, "clients": {}, "model_turns": 0}
    for client, (cfg, skill) in files.items():
        out = install(client)
        assert b"ready" in out and b"installed" in out, out[-160:]
        assert (root / skill).is_file() != plugin
        assert b"present" in install(client)
        print(client, "ready", flush=True)

    exe = base / "local/Programs/Nisaba/v2.0.0-rc.2/nisaba.py"

    def core(args, data, fail=False, project=root):
        r = subprocess.run([*command(exe), *args, "--workspace", project], cwd=project,
                           input=json.dumps(data).encode(), capture_output=True, env=env, timeout=45)
        assert bool(r.returncode) == fail, r.stderr[:200]
        return json.loads(r.stderr if fail else r.stdout)

    for client, (cfg, _) in files.items():
        text = (root / cfg).read_text(encoding="utf8")
        servers = tomllib.loads(text)["mcp_servers"] if client == "codex" else json.loads(text)["mcpServers"]
        server = servers["nisaba_v2"]
        namespace = client + "-local"
        assert [server["command"], *server["args"]] == [
            *command(exe), "mcp", "--stdio", "--workspace", str(root),
            "--context", "--memory-host", namespace, "--repo"]
        proof = report["clients"][client] = {}
        with connected(server, root, env, proof) as (call, _):
            d = call("doctor", {})
            assert d["ready"] and not d["network"] and not d["telemetry"]
            exercise_tools(call, core, lambda note: call("memory", note, True), proof, namespace, client)
        print(client, "8 tools passed", flush=True)
    for client in files:
        notes = core(["memory", "--memory-host", client + "-local"], {"op": "read"})["data"]["notes"]
        assert len(notes) == 1 and f"Synthetic {client} scope check" in str(notes)

    # Corrupt only the disposable extracted copy. Neither failure may reach approval.
    with (kit / "README.md").open("ab") as f:
        f.write(b"changed")
    assert b"Unexpected or changed file" in install("codex", invalid=True)
    with (kit / "Install-Nisaba.ps1").open("ab") as f:
        f.write(b"\n# changed")
    assert b"Unexpected cached installer" in install("codex", invalid=True)
    report["passed"] = ["cancel", "repeat", "isolation", "reject_zip", "reject_payload", "reject_installer"]
    (base / "connect.json").write_text(json.dumps(report, indent=2), encoding="utf8")
    print("PASS")


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--shell", default="pwsh.exe")
    parser.add_argument("--plugin", action="store_true")
    args = parser.parse_args()
    run(args.archive.resolve(strict=True), args.output.resolve(), args.shell, args.plugin)