"""Single-request Hermes adapter. The parent owns scope, authorization and commits."""
import base64
import contextlib
import hashlib
import io
import json
import logging
import math
import os
from pathlib import Path
import re
import sys
import time

MAX = 4 * 1024 * 1024
FRAME = 65536
TARGET = {"fact": "memory", "preference": "user", "skill": "memory"}
FILES = ("MEMORY.md", "USER.md")
READ = {"status", "read", "search", "export"}


class Failure(Exception):
    pass


def check(condition, error="invalid"):
    if not condition:
        raise Failure(error)


def encode(value):
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"),
                      allow_nan=False).encode()


def digest(value):
    return hashlib.sha256(encode(value)).hexdigest()


def seal(body):
    return {"body": body, "sha256": digest(body)}


def unseal(envelope, scope):
    body = envelope["body"]
    check(set(envelope) == {"body", "sha256"} and digest(body) == envelope["sha256"], "storage")
    check(body["scope"] == scope, "denied")
    return body


def label(value):
    check(isinstance(value, str) and re.fullmatch("[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}", value))
    return value


def keys(obj, required, optional=""):
    check(type(obj) is dict and set(required.split()) <= obj.keys() <= set((required + " " + optional).split()))


def number(value, low, high):
    check(type(value) is int and low <= value <= high)
    return value


def text(value):
    from agent.redact import redact_sensitive_text
    from tools.memory_tool import _scan_memory_content
    check(isinstance(value, str) and 0 < len(value) <= 8192 and value.strip() == value)
    check(not any(ord(c) < 32 for c in value) and not _scan_memory_content(value)
          and redact_sensitive_text(value, force=True) == value, "denied")
    return value


def metadata(task, now):
    return {"session": label(task["session"]), "created": now,
            "expires": now + 86400 * number(task.get("days", 30), 1, 365),
            "revision": label(task.get("revision", "any"))}


def validate_meta(item, now):
    label(item["session"])
    label(item["revision"])
    number(item["created"], 1, now)
    number(item["expires"], item["created"] + 1, item["created"] + 365 * 86400)


def messages(rows):
    check(isinstance(rows, list) and 1 <= len(rows) <= 128, "limit")
    for row in rows:
        keys(row, "role content", "timestamp")
        check(row["role"] in ("assistant", "user"))
        text(row["content"])
        stamp = row.get("timestamp", 1)
        check(type(stamp) in (int, float) and math.isfinite(stamp) and 0 < stamp < 32503680000)
    return rows


def permission(approved):
    from approval import write_approval as gate
    check(approved is True and gate.write_approval_enabled(gate.MEMORY) is True, "denied")
    check(gate.evaluate_gate(gate.MEMORY).blocked, "denied")
    gate.nisaba_approved = True
    try:
        check(gate.evaluate_gate(gate.MEMORY).allow, "denied")
    finally:
        gate.nisaba_approved = False


def isolate(home):
    runtime = Path(sys.executable).parent
    for key in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "HERMES_HOME", "TMP", "TEMP"):
        os.environ[key] = str(home)
    os.chdir(home)
    logging.disable(logging.CRITICAL)

    def audit(event, args):
        if event.startswith(("socket.", "subprocess.", "os.system", "os.startfile", "os.spawn", "os.exec")):
            raise PermissionError()
        if event == "open" and isinstance(args[0], str):
            path = Path(os.path.abspath(args[0]))
            if path.is_relative_to(home):
                return
            if path.is_relative_to(runtime) and not (args[2] & (os.O_CREAT | os.O_RDWR | os.O_WRONLY)):
                return
            raise PermissionError()
        if event in ("os.mkdir", "os.remove", "os.rename", "os.rmdir", "os.chdir"):
            for name in args[:2 if event == "os.rename" else 1]:
                if isinstance(name, str) and not Path(os.path.abspath(name)).is_relative_to(home):
                    raise PermissionError()

    sys.addaudithook(audit)


class Store:
    def __init__(self, home, scope, raw, migrate):
        from tools.memory_tool import MemoryStore
        self.scope = scope
        self.now = int(time.time())
        self.dir = home / "memories"
        self.dir.mkdir()
        self.dbhome = home / "sessions"
        self.dbhome.mkdir()
        self.path = self.dbhome / "state.db"
        self.notes = []
        self.sessions = {}
        self.store = MemoryStore()
        if raw:
            try:
                body = unseal(json.loads(raw), scope)
                check(encode(seal(body)) == raw, "storage")
                check(body["schema"] == (1 if migrate else 2), "conflict")
                keys(body, "schema scope files notes sessions db")
                check(set(body["files"]) <= set(FILES))
                for name, data in body["files"].items():
                    (self.dir / name).write_bytes(data.encode())
                if body["db"]:
                    self.path.write_bytes(base64.b64decode(body["db"], validate=True))
                self.notes, self.sessions = body["notes"], body["sessions"]
                if migrate:
                    for item in self.notes + list(self.sessions.values()):
                        item.setdefault("revision", "any")
                self.store.load_from_disk()
                self.validate()
            except Failure:
                raise
            except Exception:
                raise Failure("storage") from None
        else:
            check(not migrate, "conflict")
            self.store.load_from_disk()

    def entries(self):
        return {digest([target, value]): value
                for target, entries in (("memory", self.store.memory_entries), ("user", self.store.user_entries))
                for value in entries}

    def transcripts(self):
        if not self.path.exists():
            check(not self.sessions, "storage")
            return {}
        import sqlite3
        with contextlib.closing(sqlite3.connect(self.path.as_uri() + "?mode=ro", uri=True)) as conn:
            conn.execute("PRAGMA trusted_schema=OFF")
            check(conn.execute("PRAGMA quick_check").fetchall() == [("ok",)], "storage")
            actual = {sid: [] for sid, in conn.execute("SELECT id FROM sessions")}
            check(actual.keys() == self.sessions.keys(), "storage")
            for sid, role, content, stamp in conn.execute(
                    "SELECT session_id, role, content, timestamp FROM messages ORDER BY id"):
                actual[sid].append({"role": role, "content": content, "timestamp": stamp})
            return actual

    def validate(self):
        values = self.entries()
        check(len(self.notes) <= 64 and len(self.sessions) <= 16, "limit")
        check(len(values) == len(self.notes) and set(values) == {m["id"] for m in self.notes}, "storage")
        for m in self.notes:
            keys(m, "id kind session revision created expires")
            validate_meta(m, self.now)
            check(digest([TARGET[m["kind"]], text(values[m["id"]])]) == m["id"], "storage")
        rows = self.transcripts()
        check(sum(map(len, rows.values())) <= 128, "limit")
        for sid, group in rows.items():
            m = self.sessions[sid]
            keys(m, "session revision created expires")
            validate_meta(m, self.now)
            check(m["session"] == sid, "storage")
            messages(group)
        check(len(encode(self.export(rows))) <= 48000, "limit")

    def snapshot(self):
        self.store.load_from_disk()
        self.validate()
        wal = self.path.with_name("state.db-wal")
        check(not wal.exists() or wal.stat().st_size == 0, "storage")
        files = {name: (self.dir / name).read_bytes().decode() for name in FILES if (self.dir / name).exists()}
        db = base64.b64encode(self.path.read_bytes()).decode() if self.path.exists() else ""
        return encode(seal({"schema": 2, "scope": self.scope, "files": files, "db": db,
                            "notes": self.notes, "sessions": self.sessions}))

    def visible(self, m, options):
        return (self.now < m["expires"] and m["revision"] in ("any", options.get("revision", m["revision"])))

    def export(self, rows):
        values = self.entries()
        # Preserve SQLite REAL timestamps through JSON clients with different
        # float formatting. Hash the exact decimal strings on both sides.
        exported = {sid: [dict(row, timestamp=repr(row["timestamp"])) for row in group]
                    for sid, group in rows.items()}
        return seal({"schema": 2, "scope": self.scope,
                     "notes": [dict(m, text=values[m["id"]]) for m in self.notes if self.visible(m, {})],
                     "sessions": [dict(m, messages=exported[sid]) for sid, m in self.sessions.items()
                                  if self.visible(m, {})]})

    def add(self, m, value):
        target = TARGET[m["kind"]]
        check(m["id"] == digest([target, value]))
        result = self.store.add(target, text(value))
        check(result.get("success"), "limit")
        if result.get("unchanged"):
            check(any(x["id"] == m["id"] and x["kind"] == m["kind"] for x in self.notes), "conflict")
        else:
            self.notes.append(m)
        return {"id": m["id"], "unchanged": bool(result.get("unchanged"))}

    def edit(self, m, value=None):
        old = self.entries()[m["id"]]
        target = TARGET[m["kind"]]
        if value is None:
            check(self.store.remove(target, old, matched_entry=old).get("success"), "conflict")
            self.notes.remove(m)
        else:
            new = digest([target, text(value)])
            check(new == m["id"] or new not in self.entries(), "conflict")
            check(self.store.replace(target, old, value, matched_entry=old).get("success"), "limit")
            m["id"] = new
        return {"id": m["id"]}

    def writer(self):
        from persistence_assembly import open_persistence, profile_scope
        return open_persistence(profile_scope(home=self.dbhome), eager=True)

    def record(self, m, rows):
        from persistence.conversation.sessions import NewSession
        from persistence.conversation.messages import NewMessage
        sid = label(m["session"])
        messages(rows)
        if sid in self.sessions:
            previous = self.transcripts()[sid]
            check(len(rows) == len(previous) and all(row.items() <= saved.items()
                  for row, saved in zip(rows, previous)), "conflict")
            return {"unchanged": True}
        with self.writer() as db:
            db.sessions.create(NewSession(session_id=sid, source="cli"))
            for row in rows:
                db.messages.append(sid, NewMessage(**row))
        self.sessions[sid] = m
        return {"unchanged": False}

    def remove_session(self, sid):
        check(sid in self.sessions, "conflict")
        with self.writer() as db:
            db.sessions.delete(sid, media_root=str(self.dbhome / "media"))
        del self.sessions[sid]
        import sqlite3
        with contextlib.closing(sqlite3.connect(self.path)) as conn:
            conn.execute("VACUUM")

    def search(self, task):
        from persistence_assembly import open_persistence_reader
        from tools.session_search_tool import session_search
        keys(task, "op query", "limit sort current_session_id role_filter revision")
        query = text(task["query"])
        check(len(query) <= 256 and task.get("sort") in (None, "newest", "oldest", "relevance"))
        check(task.get("role_filter") in (None, "user", "assistant"))
        current = label(task["current_session_id"]) if "current_session_id" in task else None
        limit = number(task.get("limit", 3), 1, 10)
        hidden = [sid for sid, m in self.sessions.items() if not self.visible(m, task)]
        if len(hidden) == len(self.sessions):
            return {"results": []}
        with open_persistence_reader(self.dbhome) as reader:
            reply = json.loads(session_search(query=query, limit=limit, sort=task.get("sort"),
                               role_filter=task.get("role_filter"), current_session_id=current,
                               exclude_session_ids=hidden, persistence=reader))
        check(reply.get("success"), "invalid")
        results = [r for r in reply["results"] if r["session_id"] in self.sessions
                   and r["session_id"] not in hidden and r["session_id"] != current]
        return {"results": results, "sources": [self.sessions[r["session_id"]] for r in results]}

    def apply(self, task):
        op = task["op"]
        if "revision" in task:
            label(task["revision"])
        if op == "read":
            keys(task, "op", "kind revision")
            kind = task.get("kind")
            check(kind is None or kind in TARGET)
            values = self.entries()
            return {"notes": [dict(m, text=values[m["id"]]) for m in self.notes
                              if self.visible(m, task) and (m["kind"] == kind if kind else m["kind"] != "skill")]}
        if op == "search":
            return self.search(task)
        if op == "add":
            keys(task, "op kind text session", "days revision")
            check(task["kind"] in TARGET)
            m = metadata(task, self.now)
            m.update(kind=task["kind"], id=digest([TARGET[task["kind"]], task["text"]]))
            return self.add(m, task["text"])
        if op in ("delete", "update"):
            keys(task, "op id text" if op == "update" else "op id")
            m = next((m for m in self.notes if m["id"] == task["id"]), None)
            check(m is not None, "conflict")
            return self.edit(m, None if op == "delete" else text(task["text"]))
        if op == "record":
            keys(task, "op session messages", "days revision")
            return self.record(metadata(task, self.now), task["messages"])
        if op == "delete_session":
            keys(task, "op session")
            self.remove_session(label(task["session"]))
            return {"deleted": True}
        if op == "export":
            keys(task, "op")
            return {"archive": self.export(self.transcripts())}
        if op in ("import", "restore"):
            keys(task, "op archive")
            body = unseal(task["archive"], self.scope)
            keys(body, "schema scope notes sessions")
            check(body["schema"] == 2 and not self.notes and not self.sessions, "conflict")
            for m in body["notes"]:
                validate_meta(m, self.now)
                check(self.visible(m, {}))
                check(not self.add(m, m.pop("text"))["unchanged"], "conflict")
            for m in body["sessions"]:
                validate_meta(m, self.now)
                check(self.visible(m, {}))
                rows = m.pop("messages")
                for row in rows:
                    check(isinstance(row["timestamp"], str) and len(row["timestamp"]) <= 32)
                    row["timestamp"] = float(row["timestamp"])
                check(not self.record(m, rows)["unchanged"], "conflict")
            return {"imported": True}
        keys(task, "op")
        check(op in ("status", "prune", "migrate"))
        if op == "prune":
            for m in self.notes.copy():
                if not self.visible(m, {}):
                    self.edit(m)
            for sid, m in self.sessions.copy().items():
                if not self.visible(m, {}):
                    self.remove_session(sid)
        return {"schema": 2, "notes": len(self.notes), "sessions": len(self.sessions)}


def edit_skill(task):
    from tools.skill_manager_tool import _create_skill, _edit_skill
    keys(task, "op id new old")
    name = task["id"]
    check(name in ("tests-first", "syntax-first"))
    target = Path(os.environ["HERMES_HOME"]) / "skills" / name / "SKILL.md"
    for content in (task["old"], task["new"]):
        if content is not None:
            check(isinstance(content, str) and len(content.encode()) <= 2048)
            check(content.startswith(f"---\nname: {name}\ndescription: "), "invalid")
            check(content.count("---") == 2 and "\n---\n\n" in content)
    if task["old"] is not None:
        check(_create_skill(name, task["old"])["success"], "denied")
        check(target.read_text(encoding="utf8") == task["old"], "conflict")
        result = _edit_skill(name, task["new"])
    else:
        result = _create_skill(name, task["new"])
    check(result["success"], "denied")
    content = target.read_text(encoding="utf8")
    check(content == task["new"], "storage")
    return {"sha256": hashlib.sha256(content.encode()).hexdigest()}

def handle(header, raw, home):
    keys(header, "protocol scope task approved")
    check(header["protocol"] == 1 and re.fullmatch("[0-9a-f]{64}", header["scope"]))
    task = header["task"]
    if task["op"] == "skill_editor":
        check(not raw and header["approved"] is True, "denied")
        return edit_skill(task), b""
    write = task["op"] not in READ
    if write:
        permission(header["approved"])
    store = Store(home, header["scope"], b"" if task["op"] == "restore" else raw,
                  task["op"] == "migrate")
    data = store.apply(task)
    state = store.snapshot() if write else b""
    check(len(state) <= MAX and len(encode(data)) <= 54000, "limit")
    return data, state


def main():
    try:
        req = sys.stdin.buffer.readline(FRAME + 512)
        raw = sys.stdin.buffer.readline(MAX + 2)
        check(req.endswith(b"\n") and raw.endswith(b"\n") and not sys.stdin.buffer.read(1))
        home = Path(os.environ["TEMP"])
        isolate(home)
        with contextlib.redirect_stdout(io.StringIO()):
            data, state = handle(json.loads(req), raw[:-1], home)
        result = {"protocol": 1, "ok": True, "data": data}
    except Exception as exc:
        result = {"protocol": 1, "ok": False, "error": str(exc) if isinstance(exc, Failure) else "unavailable"}
        state = b""
    sys.stdout.buffer.write(encode(result) + b"\n" + state + b"\n")


if __name__ == "__main__":
    main()
