"""Offline Windows Codex regression. Only synthetic data and a disposable profile."""
from contextlib import ExitStack, closing
import json
from pathlib import Path
import subprocess
import sys
import tomllib
from tempfile import TemporaryDirectory

assert __debug__
here = Path(__file__).resolve()
sys.path.insert(0, str(here.parent))
sys.path.insert(0, str(here.parents[1] / "integrations/codex"))
from codex import Host, env_for
from context_cases import sample
from nisaba_client import NisabaClient, model_plan, prepare_discovery, prepare_plan, prepare_turn


def cut_once(exe, marker):
    # Forward discovery, then break the first request before it reaches the tool.
    with subprocess.Popen([exe, "mcp", "--stdio", "--context", "--repo", "--compact", "--direct"],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        for line in sys.stdin.buffer:
            msg = json.loads(line)
            if msg["method"] == "tools/call" and not marker.exists():
                marker.touch()
                break
            child.stdin.write(line)
            child.stdin.flush()
            if "id" in msg:
                sys.stdout.buffer.write(child.stdout.readline())
                sys.stdout.buffer.flush()
        child.stdin.close()


def negative_checks():
    calls = []

    def rpc(method, **params):
        calls.append(params["tool"])
        return failure

    client = NisabaClient(lambda: (rpc, "test"))
    for tool, args in [
        ("memory", {"op": "add"}), ("repo", {"op": "clear"}), ("simulate", {}),
        ("review", {"files": {"a.py": "a" + "ğ" * 4096}}),
        ("review", {"files": {"a.rs": "fn test() {}"}}),
    ]:
        try:
            client.read(tool, args)
        except ValueError:
            continue
        raise AssertionError(tool)
    assert not calls
    for failure, attempts in [
        ({"error": {"code": -32603, "message": "Transport closed"}}, 2),
        ({"error": {"code": -32603, "message": "Other failure"}}, 1),
        ({"result": {"isError": True}}, 1),
    ]:
        calls.clear()
        try:
            client.read("doctor", {})
        except RuntimeError:
            assert calls == ["nisaba_doctor"] * attempts
        else:
            raise AssertionError("Persistent failure was hidden")


def check_server(opts, repository):
    assert opts[0] == "-c"
    server = tomllib.loads(opts[1])["mcp_servers"]["nisaba_v2"]
    if not repository:
        assert server["enabled"] is False
        return
    assert server.get("enabled", True) and server["required"]
    assert {"--compact", "--direct", "--repo"} <= set(server["args"])
    assert "--context" not in server["args"]
    assert set(server["enabled_tools"]) == {"nisaba_repo", "nisaba_doctor"}


def compact_mcp_plan(exe, root, task):
    fixture = here.parents[1] / "tests/fixtures/nee-mcp.json"
    frames = json.loads(fixture.read_bytes())["requests"][:2]
    frames.append(dict(jsonrpc="2.0", id=2, method="tools/call",
                       params=dict(name="nisaba_plan", arguments=task)))
    data = "".join(json.dumps(msg) + "\n" for msg in frames).encode()
    result = subprocess.run([exe, "mcp", "--stdio", "--compact"], cwd=root, input=data,
                            capture_output=True, timeout=10, check=True)
    init, reply = map(json.loads, result.stdout.splitlines())
    assert "result" in init and reply["id"] == 2 and not reply["result"]["isError"]
    return json.loads(reply["result"]["content"][0]["text"])


def check_routing(exe, root):
    files = {"main.py": "def work(): return 1", "notes.md": "context", "other.py": "def unused(): pass"}
    request = sample("inspect work", files, ["other.py"])
    request.pop("mode")
    request["task"]["limits"]["steps"] = 9

    def turn(req=request, *, repository=False, **kw):
        packet, opts = prepare_turn(exe, root, req, repository=repository, **kw)
        check_server(opts, repository)
        body = json.loads(packet)
        assert body["partial"] and body["messages"] == req["messages"]
        assert {item["path"] for item in body["evidence"]} == {"main.py", "notes.md"}
        return body

    for repository in (False, True):
        direct = turn(targets=["main.py"], repository=repository)
        assert "maestro_plan" not in direct
        promoted = turn(repository=repository)
        assert promoted["maestro_plan"]["intent"] == "review"
        assert {k: v for k, v in promoted.items() if k != "maestro_plan"} == direct

    for intent, gates in (("review", []), ("change", ["build_fix"]), ("publish", ["reviewer"])):
        task = dict(request["task"], intent=intent, paths=["main.py"])
        plan, opts = prepare_plan(exe, root, task, repository=True)
        check_server(opts, True)
        assert plan == compact_mcp_plan(exe, root, task)
        assert plan["job_id"] and plan["binding"] and plan["waves"]
        assert plan["intent"] == intent and plan["unsupported"] == plan["requires_approval"] == gates
        assert request["task"]["limits"].items() <= plan["limits"].items()
        prepared = turn(intent=intent, targets=task["paths"])
        assert prepared["maestro_plan"] == {k: plan[k] for k in (
            "intent", "waves", "limits", "unsupported", "requires_approval")}
    local, opts = prepare_plan(exe, root, task)
    check_server(opts, False)
    assert local == plan

    for targets in ([], ["unknown.py"], ["other.py"], ["main.py", "main.py"]):
        try:
            turn(targets=targets)
        except ValueError:
            continue
        raise AssertionError("Invalid or optional target accepted")
    # The selected evidence fits, but adding the plan exceeds the available window.
    raw, _ = prepare_turn(exe, root, request, targets=["main.py"])
    tight = dict(request, window_tokens=request["output_tokens"] + len(raw.encode()))
    assert turn(tight, targets=["main.py"]) == direct
    try:
        turn(tight)
    except ValueError:
        pass
    else:
        raise AssertionError("Plan exceeded the input window")
    # Explicit full selection must take precedence over the default.
    raw, _ = prepare_turn(exe, root, dict(request, mode="full"), targets=["main.py"])
    assert not json.loads(raw)["partial"]
    assert not list(root.iterdir())


def check_local_discovery(exe, root):
    root.mkdir()
    task = dict(id="local", revision="r1", intent="review", paths=[])
    plan, expected = prepare_plan(exe, root, task)
    plain = {"maestro_plan": model_plan(plan)}

    def check(query, **kw):
        raw, opts, audit = prepare_discovery(exe, root, task, query, **kw)
        check_server(opts, False)
        assert opts == expected and {"excerpts", "locations"}.isdisjoint(audit["scan"])
        return json.loads(raw), audit

    assert check("balance")[0] == plain
    source = "// note\r\n" * 9 + "pub fn close_ledger() { settle(); } // private note\r\n" + "// ok\r\n" * 18
    (root / "entry.rs").write_bytes(source.encode())
    (root / "leak.rs").write_text('fn close_ledger() { let password = "sample"; }', encoding="utf8")
    (root / "tests").mkdir()
    (root / "tests/check.rs").write_text("fn close_ledger() {}", encoding="utf8")
    packet, audit = check("close_ledger")
    assert audit["candidates"] == ["entry.rs"] and audit["scan"]["coverage_warning"]
    # Exact packet shape excludes signatures, bodies, comments and other scan metadata.
    assert packet == {**plain, "locations": [dict(path="entry.rs", symbol="close_ledger", line=10)]}
    assert check("ledger")[0] == plain  # one weak match
    for name in ("one", "two", "three"):
        (root / (name + ".rs")).write_text("fn close_ledger() {}", encoding="utf8")
    assert check("close_ledger")[0] == plain  # four interchangeable candidates
    for change in (dict(paths=["entry.rs"]), dict(intent="publish")):
        try:
            prepare_discovery(exe, root, dict(task, **change), "close_ledger")
        except ValueError:
            continue
        raise AssertionError("Discovery accepted an explicit or privileged scope")
    try:
        check("ledger", window_tokens=10, output_tokens=9)
    except ValueError:
        pass
    else:
        raise AssertionError("Fallback ignored the available window")


def check_discovery(exe, codex, root, env):
    # Exercise the exact per-turn overrides without starting a model turn.
    task = dict(id="check", revision="r1", intent="review", paths=["cart.py"])
    for repository in (False, True):
        _, options = prepare_plan(exe, root, task, repository=repository)
        with closing(Host(codex, root, env, options=options)) as host:
            host.start()
            tid = host.call("thread/start", cwd=str(root), approvalPolicy="on-request",
                            sandbox="read-only", ephemeral=True)["thread"]["id"]
            rows = host.call("mcpServerStatus/list", threadId=tid, detail="toolsAndAuthOnly")["data"]
            visible = {name for row in rows if row["name"] == "nisaba_v2" for name in row["tools"]}
            assert visible == ({"nisaba_doctor", "nisaba_repo"} if repository else set())
            assert not any(event.startswith("turn/") for event in host.events)


def exercise(exe, codex, base):
    root = base / "workspace"
    root.mkdir()
    check_routing(exe, root)
    check_local_discovery(exe, base / "discovery")
    env = env_for(base, root)
    marker = base / "cut"
    args = ["-I", "-B", str(here), "--cut", str(exe), str(marker)]
    with (Path(env["CODEX_HOME"]) / "config.toml").open("a", encoding="utf8") as f:
        f.write(f'\n[mcp_servers.nisaba_v2]\ncommand = {json.dumps(sys.executable)}\n')
        f.write(f'args = {json.dumps(args)}\ncwd = {json.dumps(str(root))}\n')
    check_discovery(exe, codex, root, env)
    assert not marker.exists()
    with ExitStack() as stack:
        sessions = []

        def connect():
            host = stack.enter_context(closing(Host(codex, root, env)))
            host.start()
            tid = host.call("thread/start", cwd=str(root), approvalPolicy="on-request",
                            sandbox="read-only", ephemeral=True)["thread"]["id"]
            rows = host.call("mcpServerStatus/list", threadId=tid, detail="toolsAndAuthOnly")["data"]
            tools = next(s["tools"] for s in rows if s["name"] == "nisaba_v2")
            assert {"nisaba_doctor", "nisaba_context", "nisaba_repo"} <= tools.keys()
            assert not {"nisaba_plan", "nisaba_simulate"} & tools.keys()
            sessions.append(host)
            return host.rpc, tid

        client = NisabaClient(connect, compact_server=True)
        assert client.read("doctor", {})["ready"] and marker.exists() and len(sessions) == 2
        files = {"payment.py": 'import importlib\ncalc = importlib.import_module("rounding")\n',
                 "rounding.py": "def cents(n): return n // 10\n", "other.py": "def draw(): pass\n",
                 "trace.log": "INFO dispatched ok\n" * 300 + "WARN refund mismatch\n" + "DEBUG stage\n" * 130}
        req = sample("payment refund", files, ["rounding.py", "other.py"])
        packet = client.prepare(req)
        evidence = {row["path"]: row for row in json.loads(packet)["evidence"]}
        assert evidence.keys() == {"payment.py", "rounding.py", "trace.log"}
        assert "".join(c["text"] * c.get("repeat", 1) for c in evidence["trace.log"]["chunks"]) == files["trace.log"]
        assert client.read("review", {"objective": "check", "files": {"a.py": "ğ" * 4096}})["execution"] is False
        for name in ("auth.py", "payment.py"):
            (root / name).write_text("def refund(): pass\n", encoding="utf8")
        scan = client.read("repo", {"op": "scan", "query": "refund"})
        assert scan["coverage_warning"] and scan["indexed"] == 1 and "auth.py" not in json.dumps(scan)
        assert len(sessions) == 2 and not any(e.startswith("turn/") for s in sessions for e in s.events)
        print(json.dumps(dict(connections=len(sessions), recovered=True, model_turns=0,
                              context_bytes=len(packet.encode()), coverage_warning=True)))


if __name__ == "__main__":
    if sys.argv[1] == "--cut":
        cut_once(sys.argv[2], Path(sys.argv[3]))
    else:
        negative_checks()
        with TemporaryDirectory() as tmp:
            exercise(Path(sys.argv[1]).resolve(strict=True), sys.argv[2], Path(tmp))
