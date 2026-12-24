"""Build the shared Windows runtime and all three project adapters."""
from pathlib import Path
import re
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "memory"))
from release import assemble, check, checked, sha
sys.path.insert(0, str(ROOT / "benchmarks"))
from package_codex import FILES

PIN = "c31c37e85ae545cc50ff6f78875064b3a4289b9df5944f9c3f1e364173a6b2d1"
GEMINI = ("nisaba-v2/gemini-extension.json", "nisaba-v2/skills/nisaba-maestro/SKILL.md",
          "Install-Nisaba.ps1", "README.md")
CLAUDE = (".claude-plugin/marketplace.json", "plugins/nisaba-v2/.claude-plugin/plugin.json",
          "plugins/nisaba-v2/skills/maestro/SKILL.md", "Install-Nisaba.ps1", "README.md")


def payload(exe, runtime, stage):
    module = checked(exe)
    check(sha(module) == PIN)
    # Reject absolute developer paths in ASCII and UTF-16LE builds before staging.
    check(not re.search(rb"(?i)(?:[a-z]:[\\/](?:users|desktop)[\\/]|[\\/]\.codex[\\/])",
                        module.replace(b"\x00", b"")))
    files = assemble(exe, runtime, stage, module=True)
    adapters = ["integrations/" + name for name in ("Project.ps1", "Runtime.ps1", "Install-Runtime.ps1")]
    adapters += ["integrations/claude/" + name for name in CLAUDE]
    adapters += ["integrations/codex/" + name for name in FILES]
    adapters += ["integrations/gemini/" + name for name in GEMINI]
    adapters += ["docs/maestro.md", "docs/rust-core.md"]
    for name in adapters + ["README.txt"]:
        source = ROOT / ("integrations/README.windows.txt" if name == "README.txt" else name)
        data = checked(source).replace(b"\r\n", b"\n")
        path = stage / name
        path.parent.mkdir(exist_ok=True, parents=True)
        with path.open("wb" if name == "README.txt" else "xb") as f:
            f.write(data)
        files[name] = sha(data)
    check(files["nisaba_native.pyd"] == PIN)
    check(files["nisaba.py"] == "c5a82a27c8413563a156646f2384b878b1406917b4d1349bb6af338e28023788")
    check(files["memory/runtime.sha256"] == "0cf7b16c751e50c6db7d785880607de13c4bfa5e3a8d58a898b0f9e89cc7654b")
    check(PIN.encode() in checked(stage/"integrations/Runtime.ps1"))
    return files


def build(exe, runtime, stage, output):
    seal(payload(exe, runtime, stage), stage, output)


def seal(files, stage, output):
    with zipfile.ZipFile(output, "x") as archive:
        for name, digest in sorted(files.items()):
            data = checked(stage / name)
            check(sha(data) == digest)
            info = zipfile.ZipInfo(name)
            info.create_system = 0
            archive.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=6)
    with zipfile.ZipFile(output) as archive:
        check(archive.testzip() is None and sorted(files) == sorted(archive.namelist()))
        check(all(sha(archive.read(name)) == digest for name, digest in files.items()))
    digest = sha(checked(output))
    with output.with_suffix(".zip.sha256").open("x", encoding="ascii", newline="\n") as proof:
        proof.write(f"{digest}  {output.name}\n")
    print(digest, len(files), output.stat().st_size)


if __name__ == "__main__":
    build(*map(Path, sys.argv[1:]))
