"""Run the same selected upstream tests against raw or bundled modules.

Developer only. Run with the pinned embedded interpreter, never a live profile.
"""
import ast
import contextlib
import hashlib
import json
import logging
import os
from pathlib import Path
import sqlite3
import sys
import tempfile
import time
import zipfile

mode, source, output = sys.argv[1:]
assert mode in ("original", "packaged") and __debug__
assert hashlib.sha256(Path(source).read_bytes()).hexdigest() == (
    "659e1b2253fc413ae22bb710b7c071759e72d19a88b24a620f9ad55b150cc699")
pin = json.loads((Path(__file__).resolve().parents[1] / "memory/upstream.json").read_bytes())
sandbox = tempfile.TemporaryDirectory()
home = Path(sandbox.name)
up = home / "up"
with zipfile.ZipFile(source) as archive:
    assert archive.comment.decode() == pin["commit"]
    paths = ["tests/fixtures/storage_seed.py", "tests/fixtures/storage_holder.py",
             "tests/tools/test_memory_tool.py", "tests/tools/test_session_search.py"]
    if mode == "original":
        paths.extend(pin["files"])
    for entry in paths:
        dest = up / entry
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(archive.read(f"hermes-agent-{pin['commit']}/{entry}"))
sys.path.insert(0, str(up))
if mode == "original":
    # Only the YAML dependency may come from the bundle.
    sys.path[:] = [p for p in sys.path if not p.endswith("hermes.zip")]
    with zipfile.ZipFile(Path(sys.executable).parent / "hermes.zip") as bundle:
        for entry in bundle.namelist():
            if entry.startswith("ruamel/") and entry.endswith(".py"):
                dest = up / entry
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(bundle.read(entry))
for key in ("HERMES_HOME", "HOME", "USERPROFILE", "LOCALAPPDATA", "APPDATA", "TMP", "TEMP"):
    os.environ[key] = str(home)
logging.disable(logging.CRITICAL)
denied = []


def audit(event, args):
    if event.startswith(("socket.connect", "socket.getaddr", "socket.sendto", "subprocess.",
                         "os.system", "os.spawn", "os.startfile")):
        denied.append(event)
        raise PermissionError()


sys.addaudithook(audit)
from tools import memory_tool
from tools.memory_tool import MemoryStore, _scan_memory_content
from tools.session_search_tool import session_search
from persistence_assembly import open_persistence, open_persistence_reader, profile_scope
from tests.fixtures.storage_holder import raw_holder
from tests.fixtures.storage_seed import seed_session, seed_messages

assert ("hermes.zip" in memory_tool.__file__) == (mode == "packaged")


def original(path, names):
    for node in ast.walk(ast.parse((up / path).read_bytes())):
        if isinstance(node, ast.FunctionDef) and node.name in names:
            assert not node.decorator_list
            exec(compile(ast.Module([node], type_ignores=[]), path, "exec"), globals())


cases = ["test_add_entry", "test_overflow_returns_consolidation_context", "test_replace_entry",
         "test_replace_ambiguous_match", "test_remove_entry", "test_remove_no_match_and_empty_old_text",
         "test_add_injection_blocked", "test_replace_injection_blocked"]
security = ["test_clean_content_and_false_positives_pass", "test_injection_and_override_blocked",
            "test_exfiltration_and_secrets_blocked", "test_persistence_patterns_blocked",
            "test_invisible_unicode_blocked"]
original("tests/tools/test_memory_tool.py", cases + security + ["_blocked"])
original("tests/tools/test_session_search.py", ["_seed_modpack_sessions", "test_current_session_filtered_out"])
seen = []
for name in security:
    globals()[name](None)
    seen.append(name)
for name in cases:
    target = home / name
    memory_tool.get_memory_dir = lambda: target
    store = MemoryStore(500, 300)
    store.load_from_disk()
    globals()[name](None, store)
    seen.append(name)
target = home / "notes"
store = MemoryStore()
store.load_from_disk()
events = [store.add("memory", "Gaziantep çiçekleri 日本"), store.add("user", "Use short answers"),
          store.add("memory", "Gaziantep çiçekleri 日本")]
frozen = store.format_for_system_prompt("memory")
store.load_from_disk()
events.extend([store.replace("memory", "Gaziantep", "İzmir 日本"), store.add("memory", "temporary"),
               store.remove("memory", "temporary")])
store.load_from_disk()
notes = dict(events=events, frozen=frozen, memory=store.memory_entries, user=store.user_entries,
             version=store.committed_version("memory"), prompt=store.format_for_system_prompt("memory"),
             bytes=(target / "MEMORY.md").read_bytes().hex())
dbhome = home / "conversations"
dbhome.mkdir()
with open_persistence(profile_scope(home=dbhome), eager=True) as db:
    with open_persistence_reader(dbhome) as reader:
        test_current_session_filtered_out(None, db, reader)
        seen.append("test_current_session_filtered_out")
with open_persistence_reader(dbhome) as reader:
    def ids(**kw):
        r = json.loads(session_search(persistence=reader, limit=3, **kw))
        assert r["success"]
        return [x["session_id"] for x in r["results"]]

    ranking = {k: ids(query="modpack", sort=k) for k in ("newest", "oldest", "relevance")}
    ranking["current"] = ids(query="modpack", current_session_id="s_newest")
    ranking["miss"] = ids(query="nonexistentzzz")
    ranking["roles"] = ids(query="modpack", role_filter="user")
sessions = {}
with contextlib.closing(sqlite3.connect(dbhome / "state.db")) as conn:
    for sid, role, content in conn.execute("SELECT session_id, role, content FROM messages ORDER BY id"):
        sessions.setdefault(sid, []).append(dict(role=role, content=content))
assert len(seen) == 14 and not denied
with open(output, "x", encoding="utf8") as out:
    json.dump(dict(tests=seen, notes=notes, ranking=ranking, denied=denied, sessions=sessions), out, indent=2)
sandbox.cleanup()
print(mode, "passed", len(seen), "tests and", len(ranking), "rankings")
