"""Offline M12 review of pinned dependency snapshots. Never sends an inventory."""
import hashlib
import json
from pathlib import Path
import sys
import tomllib
import zipfile
from packaging.specifiers import SpecifierSet

assert __debug__
sys.path.insert(0, str(Path(__file__).resolve().parent))
from sbom import graph, TARGETS

root = Path(__file__).resolve().parents[1]
sources, kit, upstream, output = map(Path, sys.argv[1:])
pins = {"rustsec.data": "a6f7adc147abd8c7da81b2aa6ac72a94fec0334a187fcb1054872934d3077bbc",
        "psf.data": "6de5a4037f87836b53d5c1ea5405b0496800ee009bb89cddf3509b067f6ad272",
        "yaml.data": "f28e74190c8e8f9f6d6e2016d6f2dfdbb40e2dbc95faede8e7416e6a1f2d2c35",
        "cve.json": "ffa9fa63abbfb365883716c586de6daab1bd2365dddf1271c291e1a9f77801f2"}
for path, digest in pins.items():
    assert hashlib.sha256((sources / path).read_bytes()).hexdigest() == digest, path

# Only the simple, complete comparator sets present in this frozen RustSec snapshot.
# Fail for unfamiliar syntax rather than guessing Cargo's version semantics.
locked = tomllib.loads((root / "Cargo.lock").read_text())["package"]
deps = {(p["name"], p["version"]): p["checksum"] for p in locked if "source" in p}
findings = []
with zipfile.ZipFile(sources / "rustsec.data") as z:
    rustsec = z.comment.decode()
    for path in z.namelist():
        if "/crates/" not in path or not path.endswith(".md"):
            continue
        for name, version in deps:
            if path.split("/")[-2] != name:
                continue
            db = tomllib.loads(z.read(path).decode().split("```toml")[1].split("```")[0])
            assert db["advisory"]["package"] == name
            ranges = db["versions"]
            valid = ranges.get("patched", []) + ranges.get("unaffected", [])
            assert all(c.strip().startswith(("<", ">")) for r in valid for c in r.split(","))
            assert any(version in SpecifierSet(r) for r in valid), (name, version, db["advisory"]["id"])
            findings.append([name, version, db["advisory"]["id"]])
assert len(findings) == 14
sbom = json.loads((kit / "rust-core.cdx.json").read_bytes())
notices = (kit / "rust-notices.txt").read_text(encoding="utf8")
checked = []
for item in sbom["components"]:
    if item["type"] == "file":
        assert hashlib.sha256((kit / item["name"]).read_bytes()).hexdigest() == item["hashes"][0]["content"]
        continue
    assert item["licenses"]
    key = (item["name"], item["version"])
    if item["bom-ref"].startswith("pkg:cargo/") and item["name"] != "nisaba-core":
        assert deps[key] == item["hashes"][0]["content"] and " ".join(key)+" / " in notices
        checked.append(key)
built = set(graph(TARGETS[0])) - {("nisaba-core","0.1.0"), ("nisaba-python","0.1.0")}
assert set(checked) == built
unused = sorted(set(deps) - built)
pin = json.loads((kit / "memory/upstream.json").read_bytes())
assert hashlib.sha256(upstream.read_bytes()).hexdigest()=="659e1b2253fc413ae22bb710b7c071759e72d19a88b24a620f9ad55b150cc699"
with zipfile.ZipFile(upstream) as z:
    assert z.comment.decode() == pin["commit"]
    for path, oid in pin["files"].items():
        raw = z.read(f"hermes-agent-{pin['commit']}/{path}")
        assert hashlib.sha1(b"blob %d\0" % len(raw) + raw).hexdigest() == oid
        if path == "LICENSE":
            assert raw == (kit / "memory/LICENSE.hermes").read_bytes()
yaml = json.loads((sources / "yaml.data").read_bytes())
assert yaml["info"]["version"] == "0.18.16" and not yaml["vulnerabilities"]
assert [v["digests"]["sha256"] for v in yaml["urls"] if v["filename"].endswith(".whl")] == [
    "048f26d64245bae57a4f9ef6feb5b552a386830ef7a826f235ffb804c59efbba"]
with zipfile.ZipFile(sources / "psf.data") as z:
    psf = z.comment.decode()
    advisories = [json.loads(z.read(n)) for n in z.namelist() if "/python/" in n and n.endswith(".json")]
    newer = [a["aliases"][0] for a in advisories if a["published"][:10] > "2026-12-08"]
assert newer == ["CVE-2026-147483"]
cve = json.loads((sources / "cve.json").read_bytes())
assert cve["cveMetadata"]["cveId"] == newer[0]
cna = cve["containers"]["cna"]
assert cna["affected"][0]["modules"] == ["http.client"]
assert cna["affected"][0]["versions"][0]["lessThan"] == "3.14.12"
component = next(c for c in sbom["components"] if c["name"] == "CPython")
assert component["version"] == "3.14.11"
revision = "03cc8bb1ea4d62d069124cebba437e2c7145021c"
assert {"name":"nisaba:backport", "value":f"{newer[0]} CPython {revision}"} in component["properties"]
assert any(row["url"] == f"https://github.com/python/cpython/commit/{revision}" for row in cna["references"])
http_sha = "3b84db73b3554288c19dde9d73df2fb92803e68af6b4357e99c70ed4097aa44a"
for archive in ("python314.zip", "hermes.zip"):
    with zipfile.ZipFile(kit / "nisaba-hermes" / archive) as z:
        matches = [p for p in z.namelist() if p.lower().replace("\\", "/").startswith("http/client")]
        if archive == "python314.zip":
            assert matches == ["http/client.py"] and hashlib.sha256(z.read(matches[0])).hexdigest() == http_sha
        else:
            assert not matches
score = cna["metrics"][0]["cvssV4_0"]
assert score["baseSeverity"] == "MEDIUM"
out = dict(snapshots=pins, rustsec=rustsec, psf=psf, cargo_lock=len(deps), cargo_notices=len(checked), lock_only=unused,
           rustsec_patched_or_unaffected=findings, ruamel_yaml_listed=0, upstream_blobs=len(pin["files"]),
           advisory_count=len(advisories), python_delta_only=newer, module="http.client",
           severity=score["baseSeverity"], score=score["baseScore"], fixed_in="3.14.12", backport=revision, http_client_sha256=http_sha)
with output.open("x", encoding="utf8") as f:
    json.dump(out, f, indent=2)
print(len(checked), len(findings), len(advisories), newer, score["baseSeverity"])
