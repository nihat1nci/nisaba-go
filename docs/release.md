# Windows release candidate

**Kit 2.0.0-rc.2** targets Windows 11 x64. The [v2.0.0-rc.2 pre-release](https://github.com/nihat1nci/nisaba-go/releases/tag/v2.0.0-rc.2) includes the Windows ZIP and its SHA-256 checksum. The existing Rust crates, host plugins and protocol client retain their independent 0.1.0 metadata. Each kit has a distinct installation directory. See the [client matrix and quick start](../README.md) and [security limits](../SECURITY.md).

## What carries over

The M00 snapshot at `f1b786ca6a5fe15c07249aa72937aa207cf31102` includes work after `c620804a395ca2da969b1f855dedcb2399727ca6` under Apache-2.0. Its local backup and the separately archived private NEE repository are outside this kit. M13 verified selected blobs in the local backup only. No archive write, remote status change or user-data migration is part of this release.

| Decision | Origin and verification |
| --- | --- |
| Preserve | Role definitions, DAG scheduling and cycle tests from NEE crates/core/src/maestro.rs. Replay the original cart, role and context fixtures. |
| Adapt | Use the M01 ledger's file limits, lifecycle and child cleanup rules. Adapt install.py, docs/install.md, README.md and installer/windows/test_guard.ps1 for project previews, checks, rollback, removal and separate runtime retirement. |
| Port | Move the coordinator, evidence and journal rules from the Python Maestro implementation into Rust. Exercise cancellation, budgets, resumption, duplicate delivery and failed steps. |
| Reuse release checks | Extend compat/python/sbom.py, tools/verify_artifact.py and tools/check_artifact_guards.py through the existing v2 kit, dependency and inventory tests. Reuse tests/test_installed.py and benchmarks/m10 verification patterns with Windows lifecycle and resource probes. |
| Replace or exclude | The old wheel installer, launcher, UI, training, background work and global configuration conflict with host-owned sessions. No previous credentials, conversations, databases or models are imported. Any future migration requires separate consent. |

## Local memory compatibility

The kit includes selected components of [Nous Research Hermes Agent v1.0.8](https://github.com/NousResearch/hermes-agent/tree/a6a705983d77be85fa50121eb5f7768f4f6c321d). The source commit and 200 verified input blob IDs are listed in [upstream.json](../memory/upstream.json). The distribution metadata at that revision reads 1.0.6. The commit identifies the source.

| Component | Preserved | Scope and deviations |
| --- | --- | --- |
| MemoryStore | Load, add, deduplicate, replace, remove, serialize, capacity and prompt snapshots | Local namespaces, full IDs for edits and additional safety filters. No global profile, fuzzy edits or raw prompt output. |
| Approval and context | Upstream gate evaluation and feature checks | Rust binds the explicit decision. Three event loop functions defer asyncio imports. No interactive child or profile lookup. |
| Session search | SQLite conversation repositories, FTS5, trigram search, native ranking and current-session exclusion | Four repositories registered explicitly. Supplied text transcripts only. Logical restore rebuilds row IDs and session start metadata. |
| Skill editor | Extracted validation, scanning, creation and whole-file edit functions | Isolated staging, reviewed activation and rollback. No scripts, automatic curator, remote providers, embeddings, model calls or entire upstream agent. |

Check 14 memory tests, six ordered search results and ten editor tests plus rollback against the original sources and packaged implementation. These are component comparisons. General upstream parity is outside scope.

## Measurement and evidence

Measure cold process creation through initialization, tool listing and doctor separately from warm requests, installation and host discovery. Use a fresh local profile for each client. Compare the full and selected input on 16 paired fixtures with local tokenizers. For scaling, keep the 360 baseline requests and run 540 additional requests across 8, 64 and 240 files. Report nearest-rank p95 alongside medians, CPU and working set. Compare approved note reads with M11 in alternating seeded order and count child processes. Results are specific to one machine, with synthetic work and zero model calls.

The release evidence lives outside the signed ZIP to avoid a circular checksum. The source tree contains the build recipe in docs/distribution.md, frozen dependencies, benchmarks and the summary of reused components above. The [Windows guide](../windows/README.md) records the expected archive digest. The ZIP retains its original signed inventory. Some documents inside it refer to the earlier private test phase.

## Notices

Nisaba and the reused NEE sources use [Apache-2.0](../LICENSE). The bundled memory implementation includes [Nous Research's MIT license](../memory/LICENSE.hermes). The extracted kit includes nisaba-hermes/LICENSE.txt for CPython and its bundled notices, LICENSE.yaml for ruamel.yaml, LICENSE.hermes, LICENSES.txt and rust-notices.txt. The CycloneDX 1.6 file rust-core.cdx.json records application, build and runtime components, the CPython backport and individual runtime hashes. SHA256SUMS.txt covers packaged files and SHA256SUMS.txt.p7s authenticates that inventory with the pinned local signer.
