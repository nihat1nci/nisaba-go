# Hermes memory · source and compatibility decision

See the [tested scope](#reuse-and-parity) for local notes, session recall and deliberate exclusions.

## Immutable source

Use [NousResearch/hermes-agent v1.0.8](https://github.com/NousResearch/hermes-agent/releases/tag/v1.0.8), published 20 December 2026. The annotated tag object `23d9d59566e36e5ac6c611ec73328ed4af73762c` peels to [a6a705983d77be85fa50121eb5f7768f4f6c321d](https://github.com/NousResearch/hermes-agent/tree/a6a705983d77be85fa50121eb5f7768f4f6c321d). The tree is `0226d3eb1179b675d4cc54ea522c58d9244c3b04`. Matched 32,498 Git paths and blob IDs against the recursive GitHub API tree. The ZIP comment matched the commit and 3,087 inspected files passed Git blob checks. The ZIP SHA-256 for this acquisition is `659e1b2253fc413ae22bb710b7c071759e72d19a88b24a620f9ad55b150cc699`. Archive encapsulation can vary, so compare content against the pinned tree.

[pyproject.toml](https://github.com/NousResearch/hermes-agent/blob/a6a705983d77be85fa50121eb5f7768f4f6c321d/pyproject.toml#L7-L15) and `uv.lock` identify the distribution as 1.0.6. The update bridge allows 3.11–3.14. The upstream support comment and `.python-version` select 3.14. Do not resolve a package by the tag string alone. The local tool inventory found CPython 3.12.13 and 3.13.14 in uv. No installation was performed.

## Reuse and parity

The M01 source review above and [reuse notes](release.md#what-carries-over) identify the reviewed sources. The earlier NEE Hermes work recorded file IDs and interface research. Six of nine checked IDs still match the current pin. The archive provided no functioning Hermes memory integration. The reviewed pending WebUI code has different lifecycle and storage assumptions. Importing that data would cross consent boundaries.

| Source | Actual use and verification | Intentional boundary |
| --- | --- | --- |
| NEE `f1b786ca`, `crates/core/src/compat.rs`, `memory/lifecycle.rs`, `files.rs`, Rust and Python lifecycle tests | Reused child cleanup, bounded reads, credential and injection filters, and lifecycle test scenarios. M02 file validation and M03 journal creation helpers are shared. Test malformed inputs, limits, labels, stale approvals, concurrent writers, expiry, revision filtering, recovery and cancellation. | Only the pinned helper can run. No generic command runner, previous user database, old vector ranker or global profile. |
| Hermes `tools/memory_tool_store.py`, `tools/memory_tool.py` | Native load, add, exact pinned replace and remove. Compare serialized bytes, Unicode, deduplication, error behavior for limits and ambiguous edits, content version, frozen and refreshed prompt outputs on synthetic data. | Public edits require full ID. Raw prompts are not exposed. The CLI excludes batch patch, fuzzy destructive edits and global preferences. |
| `approval/write_approval.py`, `approval/threat_patterns.py`, `agent/redact.py` | Keep upstream `evaluate_gate` and threat checks. Two adapted functions always enable the memory gate and take the reviewed decision from Rust. The adapter verifies refusal before granting the current write. | No terminal prompts from the child, interactive channels, background staging or fail-open config lookup. Additional input filters can refuse otherwise valid text. |
| `persistence_assembly.py`, `persistence/sqlite` and `tools/session_search_tool.py` | Reuse persistence handles, SQLite schema, session creation, message appends, deletion, FTS5/trigram indexing and native ranking. Compare six exact ordered lists, including role filtering, current-session exclusion and a miss. Test recall after restart and restoration. | ZIP discovery enumerates the four required conversation repositories. Input is a supplied text transcript. Logical imports preserve message timestamps as decimal strings and rebuild internal row IDs and session start metadata. No foreign profiles, attachments, tool messages, cross-session branching or live history collection. |
| Skills, context and remote providers | Skill proposals are inert, independently filtered data. The reference prompt is tested without feeding it to a model. | Automatic host installation, curation, automatic learning, agent startup, remote memory adapters, embeddings, cloud APIs and the broader Hermes CLI are excluded. |

These tests establish the selected local behavior only. The entire Hermes agent suite, general provider lifecycle, other operating systems and native host integrations are outside this result.

## Developer build and replay

Use the locked Rust workspace and the [pinned Hermes source archive](https://codeload.github.com/NousResearch/hermes-agent/zip/a6a705983d77be85fa50121eb5f7768f4f6c321d). The [blob inventory](../memory/upstream.json) selects 200 upstream files as of M05 including the [MIT notice](../memory/LICENSE.hermes). The memory adaptations and [M05 skill editor selection](learning.md) are explicit in [package.py](../memory/package.py). The offline packager verifies the comment, selected Git blob IDs, interpreter and wheel checksums, and the [37-file runtime manifest](../memory/runtime.sha256). Build in a fresh output directory. Keep the interpreter's `LICENSE.txt` and the separate `LICENSE.hermes` and `LICENSE.yaml` together with the package. No Hermes OAuth client, developer credential or registered service is included.

Place the [CPython 3.14.11 embeddable Windows x64 distribution](https://www.python.org/downloads/release/python-31411/) and [ruamel.yaml 0.18.16 pure Python wheel](https://pypi.org/project/ruamel.yaml/0.18.16/#files) in the archive directory. Keep their published filenames. For v2.0.0-rc.2 also save the [PSF backport](https://raw.githubusercontent.com/python/cpython/03cc8bb1ea4d62d069124cebba437e2c7145021c/Lib/http/client.py) as `client-03cc8bb1ea4d62d069124cebba437e2c7145021c.py` in that directory. The packer verifies all three SHA-256 values and replaces the vulnerable bytecode with the pinned upstream source. See [security](../SECURITY.md). The developer build uses standard-library Python to verify archives, then the [embedded interpreter](https://docs.python.org/3/using/windows.html#the-embeddable-package) to precompile modules. Only developers preparing the bundle need those inputs. The reference runner additionally checks the complete ZIP acquisition hash recorded in M01 before loading selected tests.

```powershell
cargo build --release --locked
python -I -S -B -X utf8 memory/package.py $archives $hermesZip target/release/nisaba-hermes
$runtime = 'target/release/nisaba-hermes/python.exe'
& $runtime -I -S -B -X utf8 benchmarks/hermes_reference.py original $hermesZip original.json
& $runtime -I -S -B -X utf8 benchmarks/hermes_reference.py packaged $hermesZip packaged.json
if ((Get-FileHash original.json).Hash -ne (Get-FileHash packaged.json).Hash) { throw 'Parity mismatch' }
python -I -S -B -X utf8 benchmarks/hermes.py target/release/nisaba.exe original.json results.json
```

The reference runner executes fourteen selected unmodified upstream test functions with their isolated fixture equivalents. It compares a raw-source import with the packaged modules. The separate end-to-end runner exercises the released Rust boundary using disposable users and workspaces. Test JSON outputs must be fresh files. Runtime dependencies add no Rust crates.

## Windows developer release check

Keep compiler output and installed files separate. Use a fresh bundle directory, a fresh evidence file and a new ZIP path per release. Retain the prior working package. The [memory build instructions](#developer-build-and-replay) define the pinned offline archives. Rust builds in a space-free output directory on the tested GNU setup.

```powershell
cargo build --release --locked
python -I -S -B -X utf8 memory/package.py $archives $archive $runtime
python -I -S -B -X utf8 memory/release.py "$env:CARGO_TARGET_DIR\release\nisaba.exe" $runtime $install $timing $zip
python -I -S -B -X utf8 benchmarks/learning.py "$install\nisaba.exe" $learningResults
python -I -S -B -X utf8 benchmarks/startup.py "$install\nisaba.exe" $recheck
```

The packager verifies the entire helper manifest and every copied file. Before writing a ZIP it runs 20 fresh MCP sessions per mode, including the first start. M05 checks three modes and M06 adds context as a fourth. It measures Windows process creation separately from the protocol exchange and reuses each connection for 20 list calls. Every mode needs p95 below 100 ms. A single launch of 2 seconds or longer stops the gate. A slow run remains visible in the evidence. Recheck after extraction on the target computer. This release gate detects regressions. It cannot guarantee Windows process startup on every machine.

If a fresh directory already holds just the verified executable and runtime, use the staged form with Python 3.12 or later. This preserves both files and tests this exact installation. Move a passing folder as a unit on the same volume into a new versioned location. Keep the previous working version and rerun the startup check at the final path before switching clients. A failure with most time in `create_ms` happens before MCP can process requests. Save the result and retain the known working installation.

```powershell
python -I -S -B -X utf8 memory/release.py --staged "$stage\nisaba.exe" "$stage\nisaba-hermes" $stage $timing $zip
```
