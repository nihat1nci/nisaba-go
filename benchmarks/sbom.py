"""Regenerate the native build inventory from frozen Cargo metadata, without a build."""

# Adapted from NEE f1b786ca compat/python/sbom.py (Apache-2.0).
import hashlib
import json
import re
import subprocess
import tomllib
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGETS = ("x86_64-pc-windows-msvc",)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def cargo(*args):
    return subprocess.check_output(["cargo", *args, "--frozen"], cwd=ROOT).decode("utf-8")  # noqa: S603,S607


def graph(target):
    edges = defaultdict(set)
    parents = []
    for line in cargo(
        "tree",
        "-p",
        "nisaba-python",
        "--prefix",
        "depth",
        "--no-dedupe",
        "--edges",
        "normal,build",
        "--target",
        target,
    ).splitlines():
        row = re.fullmatch(r"(\d+)([a-zA-Z][\w-]*) v([^ ]+)(?: .*)?", line)
        if not row:
            raise ValueError("unexpected cargo tree format")
        depth = int(row[1])
        key = row[2], row[3]
        if depth:
            edges[parents[depth - 1]].add(key)
        edges[key].update()
        parents[depth:] = [key]
    return dict(edges)


def component(key, license_id, checksum=None):
    name, version = key
    ref = f"pkg:cargo/{name}@{version.replace('+', '%2B')}"
    record = {
        "type": "library",
        "name": name,
        "version": version,
        "bom-ref": ref,
        "purl": ref,
        "licenses": [{"expression": license_id}],
    }
    if checksum:
        record["hashes"] = [{"alg": "SHA-256", "content": checksum}]
    return record


def generate(stage):
    by_target = {target: graph(target) for target in TARGETS}
    edges = defaultdict(set)
    for target_graph in by_target.values():
        for key, deps in target_graph.items():
            edges[key].update(deps)
    lock = (ROOT / "Cargo.lock").read_bytes()
    pins = {(x["name"], x["version"]): x for x in tomllib.loads(lock.decode())["package"]}
    packages = {
        (p["name"], p["version"]): p
        for p in json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", TARGETS[0]))["packages"]
    }
    texts = defaultdict(list)
    records = {}
    for key in sorted(edges):
        p = packages[key]
        if key[0] == "nisaba-core":
            records[key] = component(key, "Apache-2.0")
            continue
        if key[0] == "nisaba-python":
            app = key
            root = component(key, "Apache-2.0")
            root["type"] = "application"
            records[key] = root
            continue
        source = Path(p["manifest_path"]).parent
        expr = p["license"].replace("MIT/Apache-2.0", "MIT OR Apache-2.0")
        if expr not in {
            "MIT",
            "Apache-2.0 OR MIT",
            "MIT OR Apache-2.0",
            "Unlicense OR MIT",
            "(MIT OR Apache-2.0) AND Unicode-3.0",
            "Zlib", "Apache-2.0", "Apache-2.0 WITH LLVM-exception",
        }:
            raise ValueError(f"review license for {key}")
        names = {f.name.lower(): f.name for f in source.iterdir()}
        paths = [names["license-mit"] if "license-mit" in names else names["license"]]
        if "Unicode-3.0" in expr:
            paths.append("LICENSE-UNICODE")
        for name in paths:
            text = (source / name).read_text(encoding="utf-8")
            texts[text].append(f"{key[0]} {key[1]} / {name}")
        item = component(key, expr, pins[key]["checksum"])
        vcs = source / ".cargo_vcs_info.json"
        if vcs.exists():
            revision = json.loads(vcs.read_bytes())["git"]["sha1"]
            item["properties"] = [{"name": "nisaba:crate:revision", "value": revision}]
        targets = [name for name, g in by_target.items() if key in g]
        item.setdefault("properties", []).append(
            {"name": "nisaba:targets", "value": ",".join(targets)}
        )
        records[key] = item
    root["hashes"] = [{"alg": "SHA-256", "content": sha((stage / "nisaba_native.pyd").read_bytes())}]
    upstream = json.loads((stage / "memory/upstream.json").read_bytes())
    for name, version, license_id in (
        ("CPython", "3.14.11", "PSF-2.0"), ("ruamel.yaml", "0.18.16", "MIT"),
        ("hermes-agent", upstream["commit"], "MIT"),
    ):
        key = name, version
        records[key] = {"type": "library", "name": name, "version": version,
                        "bom-ref": name, "licenses": [{"expression": license_id}]}
        if name == "CPython":
            records[key]["properties"] = [
                {"name": "nisaba:backport", "value": "CVE-2026-147483 CPython 03cc8bb1ea4d62d069124cebba437e2c7145021c"}
            ]
        edges[app].add(key)
    helper = stage / "nisaba-hermes"
    for path in sorted(helper.iterdir()):
        key = ("nisaba-hermes/" + path.name, "")
        records[key] = {"type": "file", "name": key[0], "bom-ref": key[0],
                        "hashes": [{"alg": "SHA-256", "content": sha(path.read_bytes())}]}
        edges[app].add(key)
    doc = {
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {
            "component": root,
            "properties": [
                {"name": "nisaba:targets", "value": ",".join(TARGETS)},
                {"name": "nisaba:kit", "value": "2.0.0-rc.2"},
                {"name": "nisaba:Cargo.lock:sha256", "value": sha(lock)},
            ],
        },
        "components": [records[k] for k in sorted(records) if records[k] != root],
        "dependencies": [
            {
                "ref": records[k]["bom-ref"],
                "dependsOn": [records[d]["bom-ref"] for d in sorted(edges[k])],
            }
            for k in sorted(records)
        ],
    }
    notices = [
        "Nisaba Rust core | v2.0.0-rc.2 native and build dependencies",
        "MIT selected where offered. Unicode terms also apply to unicode-ident.",
        "Runtime licenses: nisaba-hermes/LICENSE.txt, LICENSE.yaml, LICENSE.hermes and LICENSES.txt.",
    ]
    for text, refs in texts.items():
        notices.extend(["", *refs, "", text.rstrip()])
    return {
        "rust-core.cdx.json": json.dumps(doc, indent=2) + "\n",
        "rust-notices.txt": "\n".join(notices) + "\n",
    }
