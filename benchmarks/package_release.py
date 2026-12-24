"""v2.0.0-rc.2 offline Windows x64 kit. Run stage, sign the reviewed manifest, then seal."""
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from package_claude import ROOT, check, checked, payload, seal, sha
from sbom import generate

LIST = "SHA256SUMS.txt"
SIG = LIST + ".p7s"


def stage(exe, runtime, folder):
    files = payload(exe, runtime, folder)
    extra = {name: text.encode() for name, text in generate(folder).items()}
    for name in ("Install-Nisaba.ps1", "README.md", "README.tr.md", "SECURITY.md", "CHANGELOG.md",
                 "docs/release.md", "integrations/README.windows.txt"):
        extra[name] = checked(ROOT / name).replace(b"\r\n", b"\n")
    extra["docs/nisaba-gold.png"] = checked(ROOT / "docs/nisaba-gold.png")
    for name, data in extra.items():
        with (folder / name).open("xb") as f:
            f.write(data)
        files[name] = sha(data)
    # Keep references to development-only files readable in the offline kit.
    for path in (folder / "docs").glob("*.md"):
        def offline_link(match):
            label, target = match.groups()
            if target.startswith(("https://", "#")) or (path.parent / target.split("#")[0]).is_file():
                return match.group()
            return f"{label} (source tree `{target}`)"
        data = re.sub(r"\[([^\]\n]+)\]\(([^)]+)\)", offline_link, checked(path).decode()).encode()
        path.write_bytes(data)
        files[path.relative_to(folder).as_posix()] = sha(data)
    manifest = "".join(f"{digest}  {name}\n" for name, digest in sorted(files.items())).encode("ascii")
    with (folder / LIST).open("xb") as f:
        f.write(manifest)
    print(sha(manifest), len(files))


def package(folder, output):
    manifest = checked(folder / LIST)
    files = {}
    for line in manifest.decode("ascii").splitlines():
        digest, name = line.split("  ")
        check(name not in files and ".." not in name and not Path(name).anchor and ":" not in name)
        files[name] = digest
    files[LIST] = sha(manifest)
    files[SIG] = sha(checked(folder / SIG))
    check({p.relative_to(folder).as_posix() for p in folder.rglob("*") if p.is_file()} == files.keys())
    seal(files, folder, output)


if __name__ == "__main__":
    {"stage": stage, "seal": package}[sys.argv[1]](*map(Path, sys.argv[2:]))
