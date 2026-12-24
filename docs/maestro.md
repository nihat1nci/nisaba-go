# Agent Maestro · M03

Maestro plans a small dependency graph, checks host permissions and resources, executes through a host interface and evaluates the observed results. M03 ships an **offline simulator** and a Rust host interface. The simulator exercises the coordinator on built-in fixtures. Its results make no claim about the health of a user project.

## Try it

Install the [Windows package](rust-core.md) first. Run the commands from a trusted local project in PowerShell 7.

```powershell
$base = "$env:LOCALAPPDATA\Programs\Nisaba\v2.0.0-rc.2"
$entry = @('-I','-S','-B','-X','utf8',"$base\nisaba.py")
$task = '{"id":"review-17","revision":"r1","intent":"review","paths":["src/main.rs"]}'
$task | & "$base\nisaba-hermes\python.exe" @entry plan
$task | & "$base\nisaba-hermes\python.exe" @entry simulate
```

Both commands leave the workspace unchanged. To test recovery, the next commands explicitly create a local checkpoint for this job. Run them from the same project within the configured deadline. A fresh job needs a new ID.

```powershell
$task | & "$base\nisaba-hermes\python.exe" @entry simulate --checkpoint --one-wave
$task | & "$base\nisaba-hermes\python.exe" @entry resume
$task | & "$base\nisaba-hermes\python.exe" @entry resume
```

Expect `paused` after the first step, then `completed` with five charged steps and zero agent calls. The second resume returns the recorded result without another dispatch. Omit `--one-wave` to run all eligible steps with checkpoints. `--workspace` follows the [core path rules](rust-core.md). Terminal input and storage errors exit 2. When a command returns a report, inspect `state` and the per-role evidence even if the process exits 0.

After the normal [MCP handshake](rust-core.md), the two new read-only tools take the same task object as CLI stdin.

```jsonl
{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"nisaba_plan","arguments":{"id":"check-1","revision":"r1","intent":"inspect"}}}
{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"nisaba_simulate","arguments":{"id":"check-1","revision":"r1","intent":"inspect"}}}
```

Use a single host-owned session for a project. Both RPCs run in memory. No RPC can write a checkpoint, recover someone else’s job, supply a host profile, authorize a change or invoke an external provider. `doctor` reports core dispatch capabilities. Native delegation and embedded provider clients remain disabled. The [M08 Codex adapter](../integrations/codex/README.md) lets the host call this API.

## Task contract

The required `id` and `revision` are 1–64 ASCII characters, starting with an alphanumeric and continuing with alphanumerics, `_`, `.` or `-`. Revision is supplied by the host. Maestro does not run Git. Optional `paths` are non-sensitive relative labels with at most nine slash-separated components, each following the same character rules. Labels are at most 160 bytes, case-insensitively unique and capped by the workspace file limit. Device names and trailing dots are refused. No path is opened from a task. Unknown fields, duplicate JSON keys and positional arrays are rejected.

| Required `intent` | Route |
|---|---|
| `inspect` | Direct executor, one local tool, no planner, skills or agent calls |
| `review` | Planner, executor and security review, verifier, final review. Independent reads can share a wave. |
| `change` | Requires paths. Inserts an exclusive candidate change before verification. |
| `publish` | Requires paths. Final publication is an exclusive external operation. |

The trusted Rust `Host` supplies capabilities separately. The offline simulator supports read and verification only. A change or publication therefore stops as `unsupported`. A host with the corresponding capability also needs a durable claim and fresh approval for that specific plan and step. Missing approval results in `awaiting_approval`. Approval cannot be inferred from observations. No hosted model is selected or invoked automatically.

| Optional `limits` field | Default | Range |
|---|---:|---:|
| `steps` | 12 | 0–64 |
| `tool_calls` | 12 | 0–64 |
| `agent_calls` | 0 | 0–8 |
| `context_bytes` | 32768 | 0–262144 |
| `millis` | 120000 | 1–120000 |
| `attempts` per role | 2 | 1–3 |

A wave reserves its full dispatch cost before starting. Each attempt costs one step, one tool call and the serialized size of the plan and dispatch data, including dependency evidence and selected instructions. A parallel pair also costs two agent calls. Output is limited separately to 32768 bytes per result. These are local accounting units. No estimate is presented as billable usage. The job deadline includes pauses. The shorter per-invocation timeout from the core also applies. Cancellation and timeout are cooperative, so an embedding host must check the shared budget within blocking work.

## Coordination and evidence

- The six-role registry and stable bounded scheduler reject duplicate roles, missing edges, duplicate prerequisites and cycles. The host may add ordering constraints within its existing authorized task. It cannot add roles or remove required checks. The current host executes serially by default.
- Two concurrent reads require explicit consent, native delegation, two available cores, at least 1024 MiB available memory, two budgeted calls and matched measurements for width two. Require at least five samples with a positive pass count, no quality loss and at least 10% lower elapsed time. Missing capacity keeps the plan serial. Verification and changes run alone. A project-wide writer lock prevents concurrent persisted jobs from claiming overlapping edits.
- Skill routes match role, scope, explicit capability and the host’s allowed descriptors. Only selected `impact`, `safety` or `tests` instructions enter a dispatch. The model router filters unavailable, unsuitable, private-to-remote, over-budget or unpriced remote candidates before ordering by estimated cost, latency and ID. A recommendation conveys no authority.
- The simulator checks the plan, bounded inventory calculation, denial of an unsafe config and six frozen evaluation cases, then summarizes dependencies. Evidence records the output digest, byte count, exit status or test counts. Any failing check fails the step. Empty evidence, skipped tests and a verifier without actual test results cannot pass. Blocked descendants are skipped. Independent results survive.
- An embedding host must bind its own identity, trusted revision, grants and documented capabilities. The host must honor the idempotency key, pass real observations and treat read operations as side-effect free. No real Codex, Claude Code or Gemini CLI adapter was exercised in M03.

## Recovery boundary

`.nisaba/maestro/v1-<digest>.json` is keyed by project and request ID. The binding includes revision, task, limits, core config, host profile and plan. Resume requires the identical task and binding. Use a fresh ID for a new run. A single writer holds `writer.lock`. Each snapshot is written to a new file, synced and renamed in the same directory. A checksum and sequence detect corruption and conflicting updates during the run. This assumes trusted local storage. A checksum cannot authenticate a hostile local writer or detect replacement by a complete older snapshot.

No raw paths, instructions or tool output enter the journal. Records stay local until the owner removes them. Use an idle project for retention cleanup. Preserve records needed for deduplication. A crash may leave an unused temporary file. The next run reads only the named snapshot.

Interrupted reads can retry within their attempt and resource bounds. Completed work is preserved. An interrupted write becomes `interrupted` and requires independent reconciliation before any new job. The test suite exercises this case with an actual child process exit after claiming a simulated write.

## Source record and verification

The source is the verified NEE snapshot `f1b786ca6a5fe15c07249aa72937aa207cf31102`, including pending work. Copyright 2026 nihat1nci, [Apache-2.0](../LICENSE). See the [reuse notes](release.md#what-carries-over) and [release scope](release.md). Original IDs are recorded locally in `artifacts/M03/source.json` and `optimizer.json`.

| Pinned source | M03 use |
|---|---|
| `crates/core/src/maestro.rs`, `contracts.rs` | Reused the role enum, node and schedule algorithm, label checks, cycle test and dependency structure. Adapted states and capabilities to the four host-neutral intents. |
| `crates/core/src/team.rs`, `governor/policy.rs` | Reused measurement validation, useful-team threshold and checked step subtraction. Applied conservative capacity gates and whole-wave reservations to foreground tasks. |
| `crates/core/src/optimizer.rs`, `router.rs` | Preserved descriptor and instruction lookup. Adapted denial before scoring for advisory routing without transport or credential access. |
| `crates/core/src/files.rs`, `compat/python/maestro_journal.py`, `maestro.py`, `maestro_team.py`, `src/nisaba_ai/graph.py` | Reused exclusive file creation and sync. Ported consent binding, claim-before-action, finite attempts and replay rules. One small snapshot avoids a Python or database runtime. The original platform publication helpers require unsafe Windows calls, so the implementation uses safe Rust file APIs. |
| `tests/test_graph.py`, Rust inline tests, `crates/core/tests/router.rs`, `compat/python/test_{maestro,team,team_providers,calibrate}.py` | Ran the four original graph tests through the M01 pinned harness. Adapted dependency, concurrency, missing capability, budget, route, interruption and duplicate-delivery cases for the current host boundary. |
| Previously unpublished `installer/webui/maestro.mjs` and `test-extended.mjs` | Used unavailable provider and bounded result scenarios only. Excluded the legacy desktop transport and direct CLI execution. |

[The offline benchmark](../benchmarks/maestro.py) adapts the M02 timing client. Each of 20 new processes completes initialization and lists tools before 100 doctor calls and 100 direct simulations. The run stops early if startup exceeds five seconds. Timings are machine-specific. Use an existing output directory and a new evidence filename.

```powershell
python -I -S -B -X utf8 benchmarks/maestro.py $bin (Get-Location).Path .\timings.json
cargo test --locked --release --test maestro performance_direct -- --nocapture
```

Python is used only by the optional development benchmark. On this Windows GNU setup, removing forced ThinLTO from the release profile reduced the measured startup delay. The underlying OS cause is unconfirmed. The binary grew relative to M02 and now includes Maestro. No security exclusions, signature changes, persistent helper or prelaunch are needed for these measurements.
