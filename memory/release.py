"""Assemble an offline Windows release in a fresh directory, then verify the actual installation."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "benchmarks"))
from startup import measure

HELPER = "nisaba-hermes"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def check(ok):
    if not ok:
        raise ValueError("Unexpected release layout or checksum")


def manifest():
    return {name: digest for digest, name in (line.split("  ") for line in
            (ROOT / "memory/runtime.sha256").read_text(encoding="ascii").splitlines())}


def checked(path):
    check(path.is_file() and not path.is_symlink() and path.stat().st_nlink == 1)
    return path.read_bytes()


def assemble(exe, runtime, output, staged=False, *, module=False):
    # A prebuilt pair can be tested and published without replacing the executable.
    if staged:
        check(output.is_dir() and not output.is_symlink() and not output.is_junction())
        check({p.name for p in output.iterdir()} == {"nisaba.exe", HELPER})
        check(exe == output / "nisaba.exe" and runtime == output / HELPER)
        check(runtime.is_dir() and not runtime.is_symlink() and not runtime.is_junction())
    else:
        check(not output.exists())
    expected = manifest()
    check({f.name for f in runtime.iterdir()} == expected.keys())
    if module:
        check(not staged and exe.name == "nisaba_native.pyd")
        files = {"nisaba_native.pyd": checked(exe),
                 "nisaba.py": checked(ROOT / "bindings/python/nisaba.py").replace(b"\r\n", b"\n"),
                 "LICENSES.txt": checked(ROOT / "bindings/python/LICENSES.txt").replace(b"\r\n", b"\n")}
    else:
        files = {"nisaba.exe": checked(exe) if staged else exe.read_bytes()}
    for name, digest in expected.items():
        check(Path(name).name == name)
        data = checked(runtime / name)
        check(sha(data) == digest)
        files[f"{HELPER}/{name}"] = data
    for name in ("LICENSE", "memory/LICENSE.hermes", "memory/runtime.sha256",
                 "memory/upstream.json", "docs/learning.md", "docs/memory.md", "docs/context.md",
                 "docs/repo.md"):
        files[name] = checked(ROOT / name)
    files["README.txt"] = (ROOT / "memory/README.windows.txt").read_bytes()
    output.mkdir(parents=True, exist_ok=staged)
    for name, data in files.items():
        target = output / name
        if not (staged and (name == "nisaba.exe" or name.startswith(HELPER + "/"))):
            target.parent.mkdir(parents=True, exist_ok=True)
            with target.open("xb") as f:
                f.write(data)
        check(checked(target) == data)
    return {k: sha(v) for k, v in files.items()}


def release(args):
    files = assemble(args.exe, args.runtime, args.out, args.staged)
    exe = (args.out / "nisaba.exe").resolve(strict=True)
    timing = measure(exe, args.timing)
    check(timing["sha256"] == files["nisaba.exe"])
    with zipfile.ZipFile(args.bundle, "x") as z:
        for name, digest in sorted(files.items()):
            data = checked(args.out / name)
            check(sha(data) == digest)
            info = zipfile.ZipInfo(name)
            info.create_system = 0
            z.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=6)
    with zipfile.ZipFile(args.bundle) as z:
        check(z.testzip() is None and len(z.namelist()) == len(files))
        check(all(sha(z.read(k)) == h for k, h in files.items()))
        # Treat each deployment as a new Windows startup measurement.
        if args.verify_copy:
            target = args.verify_copy
            check(target.is_absolute() and target.parent.resolve(strict=True) == target.parent)
            target.mkdir()
            for name, digest in files.items():
                path = target / name
                path.parent.mkdir(parents=True, exist_ok=True)
                with path.open("xb") as fd:
                    fd.write(z.read(name))
                check(sha(checked(path)) == digest)
            copy = measure(target / "nisaba.exe", args.timing.with_suffix(".copy.json"))
            check(copy["sha256"] == files["nisaba.exe"])
    print(json.dumps(dict(entries=len(files), sha256=sha(args.bundle.read_bytes()),
                          executable=files["nisaba.exe"], bytes=args.bundle.stat().st_size)))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "runtime", "out", "timing", "bundle"):
        p.add_argument(name, type=Path)
    p.add_argument("--staged", action="store_true",
                   help="Finish a fresh folder already containing only the executable and verified runtime")
    p.add_argument("--verify-copy", type=Path, help="Extract the verified ZIP to a new absolute directory and require a fresh startup pass")
    release(p.parse_args())
