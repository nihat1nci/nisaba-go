"""Build the isolated Windows memory helper from pinned inputs, offline."""
import argparse
import ast
import hashlib
import io
import json
import subprocess
from pathlib import Path
import zipfile

HERE = Path(__file__).resolve().parent
PYTHON = "python-3.14.11-embed-amd64.zip"
WHEEL = "ruamel.yaml-0.18.16-py3-none-any.whl"
PIN = json.loads((HERE / "upstream.json").read_bytes())
# PSF-2026-54, CPython 3.14 branch, Lib/http/client.py under the PSF license.
HTTP_FIX = "client-03cc8bb1ea4d62d069124cebba437e2c7145021c.py"
DIGESTS = {
    HTTP_FIX: "3b84db73b3554288c19dde9d73df2fb92803e68af6b4357e99c70ed4097aa44a",
    PYTHON: "52b9775fe08eb7344068fb2ea161482cd78fdccbbe921603271cd60aaaec5964",
    WHEEL: "048f26d64245bae57a4f9ef6feb5b552a386830ef7a826f235ffb804c59efbba",
}


def check(ok):
    if not ok:
        raise ValueError("Dependency or packaging mismatch")


def sha(data):
    return hashlib.sha256(data).hexdigest()


# Copy only the pinned editor's pure validation, create and whole-file edit
# paths. No hub, profile discovery, scripts, patch, delete or plugin dispatcher.
EDITOR = set("""
MAX_NAME_LENGTH MAX_DESCRIPTION_LENGTH MAX_SKILL_CONTENT_CHARS VALID_NAME_RE
_FRONTMATTER_END_RE _NAME_RULE _check_identifier _validate_name _validate_category
_validate_frontmatter _description_budget_error _validate_content_size _description_of
_description_preview _security_scan_skill _guarded_write _add_description_prompt_preview
_attach_lint_findings _create_skill _edit_skill
""".split())


def select(data, names):
    lines = data.decode().splitlines(keepends=True)
    selected = {}
    for node in ast.parse(data).body:
        key = getattr(node, "name", None)
        if isinstance(node, ast.Assign):
            key = getattr(node.targets[0], "id", None)
        if key in names:
            selected[key] = "".join(lines[node.lineno - 1:node.end_lineno])
    check(selected.keys() == names)
    return ("\n" + "\n".join(selected.values())).encode()

def adapt(name, data):
    if name == "tools/context.py":
        # The isolated store needs host_feature_enabled, never an event loop.
        # Preserve the three upstream async entry points and their docstrings.
        tree = ast.parse(data)
        functions = [node for node in tree.body if isinstance(node, ast.FunctionDef) and
                     any(isinstance(n, ast.Name) and n.id == "asyncio" for n in ast.walk(node))]
        check([fn.name for fn in functions] == ["_get_tool_loop", "_get_worker_loop", "run_async"])
        lines = data.decode().splitlines(keepends=True)
        check(lines.count("import asyncio\n") == 1)
        for fn in reversed(functions):
            check(ast.get_docstring(fn))
            lines.insert(fn.body[0].end_lineno, "    import asyncio\n")
        lines.remove("import asyncio\n")
        return "".join(lines).encode()
    if name == "tools/skill_manager_tool.py":
        prefix = (HERE / "skill_adapter.py").read_bytes().replace(b"\r\n", b"\n")
        return prefix + select(data, EDITOR)
    if name == "tools/skill_manager_guards.py":
        return b"from pathlib import Path\nfrom typing import Any\n" + select(
            data, {"_is_path_redirect", "_refusal"})
    if name == "persistence/sqlite/__init__.py":
        # zipimport has no directory on disk for the upstream rglob.
        s = data.decode()
        begin = s.index('    for module in sorted(_PACKAGE_DIR.rglob(')
        end = s.index('    from . import _backend', begin)
        return (s[:begin] + '''    for repository in ("lineage", "messages", "search", "sessions"):
        importlib.import_module(f"persistence.sqlite.conversation.{repository}")
''' + s[end:]).encode()
    if name == "approval/write_approval.py":
        # Preserve evaluate_gate. Fail closed instead of probing a global CLI
        # config or prompting outside the parent process.
        lines = data.decode().splitlines(keepends=True)
        bodies = {
            "write_approval_enabled": "return True",
            "_prompt_inline_memory_approval": "return globals().get('nisaba_approved') is True",
        }
        for node in reversed(ast.parse(data).body):
            if isinstance(node, ast.FunctionDef) and node.name in bodies:
                lines[node.body[0].lineno - 1:node.end_lineno] = ["    " + bodies.pop(node.name) + "\n"]
        check(not bodies)
        return "".join(lines).encode()
    return data


# Compile with the pinned embedded interpreter, independent of the build machine.
# PEP 552 unchecked hashes are covered by the full bundle manifest.
COMPILE = """
import importlib.util, marshal, zipfile
with zipfile.ZipFile('hermes.zip', 'a') as bundle:
    for name in bundle.namelist():
        if name.endswith('.py'):
            source = bundle.read(name)
            data = importlib.util.MAGIC_NUMBER + (1).to_bytes(4, 'little') + importlib.util.source_hash(source)
            info = zipfile.ZipInfo(name+'c')
            info.create_system = 0
            info.external_attr = 0x20
            bundle.writestr(info, data + marshal.dumps(compile(source, name, 'exec')))
"""

def patched_stdlib(data, source):
    # Replace the affected bytecode with the exact PSF-fixed source. Session
    # search imports the library transitively even when sockets are denied.
    check(sha(source) == DIGESTS[HTTP_FIX])
    result = io.BytesIO()
    with zipfile.ZipFile(io.BytesIO(data)) as src, zipfile.ZipFile(result, "w") as dst:
        check([p for p in src.namelist() if p.startswith("http/client")] == ["http/client.pyc"])
        for entry in src.infolist():
            if entry.filename == "http/client.pyc":
                entry.filename = "http/client.py"
                dst.writestr(entry, source)
            else:
                dst.writestr(entry, src.read(entry))
    return result.getvalue()


def build(archives, source, out):
    check(not out.exists())
    parts = {}
    for name, digest in DIGESTS.items():
        check(sha((archives / name).read_bytes()) == digest)
    with zipfile.ZipFile(source) as upstream:
        check(upstream.comment.decode() == PIN["commit"])
        for name, oid in PIN["files"].items():
            raw = upstream.read(f"hermes-agent-{PIN['commit']}/{name}")
            check(hashlib.sha1(b"blob %d\0" % len(raw) + raw).hexdigest() == oid)
            parts[name] = adapt(name, raw)
    check(parts["LICENSE"] == (HERE / "LICENSE.hermes").read_bytes())
    with zipfile.ZipFile(archives / WHEEL) as wheel:
        for name in wheel.namelist():
            if name.endswith(".py") or "dist-info/" in name:
                parts[name] = wheel.read(name)
    parts["nisaba_bridge.py"] = (HERE / "bridge.py").read_bytes().replace(b"\r\n", b"\n")
    parts["ruamel/"] = b""
    for key in list(parts):
        for parent in Path(key).parents:
            if parent.name:
                parts[parent.as_posix() + "/"] = b""
    out.mkdir(parents=True)
    with zipfile.ZipFile(archives / PYTHON) as python:
        for name in python.namelist():
            check(Path(name).name == name)
            if name not in ("pythonw.exe", "python.cat", "python314._pth", "_remote_debugging.pyd"):
                data = python.read(name)
                if name == "python314.zip":
                    data = patched_stdlib(data, (archives / HTTP_FIX).read_bytes())
                (out / name).write_bytes(data)
    (out / "python314._pth").write_bytes(b"python314.zip\n.\nhermes.zip\n")
    with zipfile.ZipFile(out / "hermes.zip", "w") as bundle:
        for name, data in sorted(parts.items()):
            info = zipfile.ZipInfo(name)
            info.create_system = 0
            info.external_attr = 0x10 if name.endswith("/") else 0x20
            bundle.writestr(info, data)
    subprocess.run([out.resolve() / "python.exe", "-I", "-S", "-B", "-c", COMPILE],
                   cwd=out, check=True, timeout=60)

    (out / "LICENSE.hermes").write_bytes(parts["LICENSE"])
    (out / "LICENSE.yaml").write_bytes(next(v for k, v in parts.items() if k.endswith(".dist-info/licenses/LICENSE")))
    return "".join(f"{sha(f.read_bytes())}  {f.name}\n" for f in sorted(out.iterdir(), key=lambda p:p.name))


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("archives", type=Path)
    ap.add_argument("hermes_source_zip", type=Path)
    ap.add_argument("out", type=Path)
    ap.add_argument("--candidate", type=Path, help="Save a separate manifest for developer review")
    args = ap.parse_args()
    inventory = build(args.archives, args.hermes_source_zip, args.out)
    if args.candidate:
        with args.candidate.open("x", encoding="ascii", newline="\n") as f:
            f.write(inventory)
    else:
        check(inventory == (HERE / "runtime.sha256").read_text(encoding="ascii"))
    print("verified", len(PIN["files"]), "upstream files,", inventory.count("\n"), "runtime files")
