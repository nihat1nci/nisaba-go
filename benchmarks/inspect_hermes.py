"""Recompute M01 static import inventories without importing or installing Hermes."""
import ast
import hashlib
import json
import re
import sys
import tomllib
import zipfile
from pathlib import Path

PIN = "a6a705983d77be85fa50121eb5f7768f4f6c321d"
TREE = "0226d3eb1179b675d4cc54ea522c58d9244c3b04"
GROUPS = {
    "store": ["tools.memory_tool_store"],
    "memory": ["tools.memory_tool", "tools.memory_tool_store", "agent.memory_context"],
    "search": ["tools.session_search_tool", "persistence_assembly", "persistence.sqlite.conversation.search"],
    "skills": ["tools.skill_manager_tool", "tools.skills_tool"],
    "curator": ["agent.curator"],
    "external": ["agent.memory_manager", "agent.memory_provider", "agent.agent_init_memory_provider"],
}
archive, tree, out = map(Path, sys.argv[1:])
out.mkdir(parents=True, exist_ok=False)
z = zipfile.ZipFile(archive)
metadata = json.loads(tree.read_text("utf-8-sig"))
if z.comment.decode() != PIN or metadata["truncated"] or metadata["sha"] != TREE:
    raise ValueError("Wrong source pin or truncated GitHub tree")
rows = {r["path"]: r for r in metadata["tree"]}
checked = {}


def save(name, value):
    (out / name).write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", "utf-8")


def read(p):
    data = z.read("hermes-agent-" + PIN + "/" + p)
    git_id = hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()
    if rows[p]["sha"] != git_id:
        raise ValueError("GitHub blob differs: " + p)
    checked[p] = git_id
    return data.decode("utf-8-sig")


def path(module):
    base = module.replace(".", "/")
    for file in (base + "/__init__.py", base + ".py"):
        if file in rows:
            return file


# Distinguish imports evaluated at module top level from references in
# conditionals, optional fallback imports and function bodies.
graph = {}
dynamic = {}
unparsed = {}


def refs(p):
    if p in graph:
        return graph[p]
    s = read(p)
    try:
        tree = ast.parse(s)
    except SyntaxError as exc:
        unparsed[p] = exc.lineno
        graph[p] = []
        return []
    edges = []
    top = set(tree.body)
    for node in ast.walk(tree):
        names = []
        if isinstance(node, ast.Import):
            names = [a.name for a in node.names]
        elif isinstance(node, ast.ImportFrom):
            base = (p.split("/")[:-node.level] if node.level else [])
            module = ".".join(base + ([node.module] if node.module else []))
            if module:
                names.append(module)
            for alias in node.names:
                candidate = (module + "." if module else "") + alias.name
                if path(candidate):
                    names.append(candidate)
        elif isinstance(node, ast.Call) and getattr(node.func, "attr", getattr(node.func, "id", "")) in (
                "import_module", "__import__", "load_module", "spec_from_file_location"):
            dynamic.setdefault(p, []).append(node.lineno)
            if node.args and isinstance(node.args[0], ast.Constant) and isinstance(node.args[0].value, str):
                names = [node.args[0].value]
        for name in names:
            edges.append([node.lineno, name, node in top])
    graph[p] = edges
    return edges


def closure(roots, conditional):
    seen, pending, local, other, standard = set(), list(roots), set(), set(), set()
    while pending:
        name = pending.pop()
        if name in seen:
            continue
        seen.add(name)
        parts = name.split(".")
        files = [path(".".join(parts[:n])) for n in range(1, len(parts) + 1)]
        if not any(files):
            (standard if parts[0] in sys.stdlib_module_names else other).add(parts[0])
        for p in files:
            if p and p not in local:
                local.add(p)
                pending.extend(mod for _, mod, direct in refs(p) if direct or conditional)
    return dict(local=sorted(local), external_or_unresolved=sorted(other), stdlib=sorted(standard),
                dynamic_sites={p: dynamic[p] for p in sorted(local & dynamic.keys())},
                parse_gaps={p: unparsed[p] for p in sorted(local & unparsed.keys())})


project = tomllib.loads(read("pyproject.toml"))["project"]
lock = tomllib.loads(read("uv.lock"))
legal = sorted(p for p in rows if re.search(
    r"(?i)(?:^|/)(?:NOTICE|THIRD.PARTY.NOTICES|COPYING|LICENSE)(?:[.].*)?$", p))
for p in legal:
    read(p)
fixtures = [p for p in rows if re.search(
    r"^tests/(?:fixtures/(?:prompt_surface/tools/(?:memory|skill_manage|skill_view|skills_list)\.json|"
    r"session-resume-active-turn\.json)|(?:tools|agent)/test_(?:memory_tool|session_search|skill_manager|"
    r"curator|memory_context|memory_write_bridge|inline_session_search_profile|pre_compress_memory).*\.py)$", p)]
for p in fixtures:
    read(p)
save("inventory.json", dict(pin=PIN, tree=TREE, version=project["version"], license=project["license"],
                            python=project["requires-python"], runtime=read(".python-version").strip(),
                            direct=project["dependencies"], extras=sorted(project["optional-dependencies"]),
                            locked=sorted({x["name"] + "==" + x.get("version", "local") for x in lock["package"]}),
                            terms=legal, fixtures=sorted(fixtures), roots=GROUPS))
for group, roots in GROUPS.items():
    if not all(path(m) for m in roots):
        raise ValueError(roots)
    for full in [False, True]:
        result = closure(roots, full)
        name = group + ("-all" if full else "-eager")
        save(name + ".json", result)
        print(name, len(result["local"]), len(result["external_or_unresolved"]),
              len(result["dynamic_sites"]), len(result["parse_gaps"]))
save("imports.json", graph)
save("checked.json", checked)
print("Git blobs verified", len(checked), "terms", len(legal), "test inputs", len(fixtures))
