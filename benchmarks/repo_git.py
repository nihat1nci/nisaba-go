"""Offline, throwaway Git boundary test for M07. No repository-provided commands."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from startup import command as launch

assert __debug__
binary, output = map(Path, sys.argv[1:])
binary = binary.resolve(strict=True)
git = Path(shutil.which("git")).resolve(strict=True)
env = dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
           GIT_CONFIG_COUNT="0", GIT_TERMINAL_PROMPT="0")


def fixture(root):
    def run(*args):
        subprocess.run([git, "-c", "core.hooksPath=" + os.devnull, "-c", "core.autocrlf=false",
                        "-c", "user.name=fixture", "-c", "user.email=local@example.invalid",
                        "-c", "commit.gpgSign=false", *args],
                       cwd=root, env=env, check=True, capture_output=True)

    def put(path, data):
        (root / path).write_bytes(data.encode())

    run("init", "-q", "-b", "main")
    put("a.py", "def refund():\n    return 2\n")
    put("d.py", "def old(): pass\n")
    put("s.py", "def obsolete(): pass\n")
    put("clean.py", "def stable(): pass\n")
    put("ignored.py","def refund(): pass\n")
    put("key.py", "password = 'private_marker'\n")
    run("add", ".")
    run("commit", "-m", "fixture")
    put(".gitignore","ignored.py\n")
    put("a.py", "def refund():\n    return 3\n")
    put("new.py","def refund(): pass\n")
    run("add","a.py","new.py")
    run("rm","s.py")
    put("a.py", "def refund():\n    return 5\n")
    put("ignored.py","print('skip')\n")
    put("key.py","print('skip')\n")
    put("Ödeme.py","def refund(): pass\n")
    (root / "d.py").unlink()
    put(".gitattributes","*.py filter=trap diff=trap\n")
    for key in ["filter.trap.clean","diff.trap.textconv","core.fsmonitor"]:
        run("config",key,"echo executed > UNEXPECTED")
    index = root / ".git/index"
    before = hashlib.sha256(index.read_bytes()).digest()
    args = [*launch(binary),"repo","--repo-git",git]
    start = time.perf_counter()
    p = subprocess.run(args, input=b'{"op":"scan","query":"refund","git":true}',
                       cwd=root, capture_output=True, timeout=50)
    elapsed_ms = (time.perf_counter()-start)*1000
    assert not p.returncode, (p.stdout[:300],p.stderr[:300])
    reply=json.loads(p.stdout)
    assert not (root / "UNEXPECTED").exists()
    assert hashlib.sha256(index.read_bytes()).digest() == before
    assert b"private_marker" not in p.stdout and b"ignored.py" not in p.stdout and b"key.py" not in p.stdout
    changes={c["path"]:c for c in reply["git"]["files"]}
    assert set(changes)=={"a.py","d.py","s.py","new.py","Ödeme.py"}, changes
    for stage in ["staged","worktree"]:
        assert changes["a.py"][stage] == dict(status="modified",line=2,before=1,after=1)
    assert changes["Ödeme.py"]["untracked"]
    assert changes["d.py"]["worktree"]["status"]=="deleted"
    assert changes["s.py"]["staged"]["status"]=="deleted"
    assert changes["new.py"]["staged"]["status"]=="added"
    assert reply["files"][0]["changed"]
    return dict(changes=changes, git_ms=elapsed_ms, unchanged_index=True, no_execution=True)


with tempfile.TemporaryDirectory() as folder:
    root=Path(folder)/"Örnek 日本"
    root.mkdir()
    data=fixture(root)
    with output.open("x", encoding="utf8") as f:
        json.dump(data,f)
    print("Git passed",round(data["git_ms"],1),"ms")
