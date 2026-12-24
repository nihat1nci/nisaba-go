"""Build a project adapter archive. Reuse the M07 local release checks."""
from pathlib import Path
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "memory"))
from release import check, checked, sha

PLUGIN = "plugins/nisaba-v2/"
SKILL = PLUGIN + "skills/nisaba-v2/"
FILES = (".agents/plugins/marketplace.json", PLUGIN + "plugin.json",
         SKILL + "SKILL.md", SKILL + "agents/openai.yaml", "Install-Nisaba.ps1", "README.md")


def build(output):
    base = ROOT / "integrations/codex"
    package = {name: checked(base / name).replace(b"\r\n", b"\n") for name in FILES}
    # Keep M08's standalone archive layout. Source checkouts share one transaction.
    marker = b'. "$PSScriptRoot\\..\\Project.ps1"'
    check(package["Install-Nisaba.ps1"].count(marker) == 1)
    shared = checked(base.parent / "Project.ps1").replace(b"\r\n", b"\n")
    runtime = checked(base.parent / "Runtime.ps1").replace(b"\r\n", b"\n")
    shared = shared.replace(b'. "$PSScriptRoot\\Runtime.ps1"', runtime)
    package["Install-Nisaba.ps1"] = package["Install-Nisaba.ps1"].replace(marker, shared)
    package["LICENSE"] = checked(ROOT / "LICENSE").replace(b"\r\n", b"\n")
    with zipfile.ZipFile(output, "x") as archive:
        for name, content in sorted(package.items()):
            archive.writestr(zipfile.ZipInfo(name), content, compress_type=zipfile.ZIP_DEFLATED, compresslevel=6)
    with zipfile.ZipFile(output) as archive:
        check(archive.testzip() is None and sorted(package) == sorted(archive.namelist()))
        check(all(archive.read(name) == data for name, data in package.items()))
    digest = sha(checked(output))
    with output.with_suffix(".zip.sha256").open("x", encoding="ascii", newline="\n") as proof:
        proof.write(f"{digest}  {output.name}\n")
    print(digest)


if __name__ == "__main__":
    build(Path(sys.argv[1]))
