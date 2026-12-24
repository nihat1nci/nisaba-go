# Native core and stdio contract · M02

[Agent Maestro in M03](maestro.md) adds two read-only MCP tools and the CLI commands `plan`, `simulate` and `resume`. [Controlled learning in M05](learning.md) adds an opt-in skill review tool and local skills CLI. The M02 commands below retain their original scope.

One workspace member builds the `nisaba_core` library and the `nisaba` command. The command runs on demand. Its lifetime is one request or one host-owned stdio session. There is no listener, launcher, automatic registration or background service. This stage performs no model calls, telemetry, project code execution or project writes.

## Windows package · v2.0.0-rc.2

The Windows ZIP uses the signed native module built from this same crate. The interpreter supplied with the memory component starts in isolated mode. The small entry script passes the argument vector to Rust. The command parser, MCP loop, storage, memory approvals and cancellation are the same as in the development binary. The memory bridge still runs in a separate, bounded process with its own verified runtime. No extra provider, listener or service is involved.

Developer builds use Rust 1.95, the x64 MSVC target, rust-lld and the MSVC, UCRT and UM x64 import libraries on `LIB`. Set `CARGO_TARGET_DIR` to an absolute path. Cache the dependencies in `Cargo.lock` first. Run `./bindings/python/Build-Windows.ps1` in PowerShell 7. The stable Python ABI binding uses PyO3 0.30.1. See the [upstream build guide](https://pyo3.rs/main/building-and-distribution). Release assembly requires the exact approved signed module and helper hashes. A different build requires review and updated pins. Never add the local signing certificate to trusted roots.

After applying the [project setup](../integrations/gemini/README.md), use the installed command prefix below wherever these development guides show an executable. Preserve the selected workspace and memory namespace.

```powershell
$base = "$env:LOCALAPPDATA\Programs\Nisaba\v2.0.0-rc.2"
$entry = @('-I','-S','-B','-X','utf8',"$base\nisaba.py")
& "$base\nisaba-hermes\python.exe" @entry doctor
```

## Build and run

Development uses stable Rust 1.95.0 with rustfmt, Clippy and a linker for the target. The dependency versions and registry checksums are in `Cargo.lock`. Offline builds need the locked packages cached in advance. The binary itself needs neither Cargo nor Python.

On the tested Windows GNU toolchain, MinGW `dlltool` splits intermediate filenames at spaces. With a checkout such as `Nisaba v2`, set `CARGO_TARGET_DIR` to an absolute, writable, space-free path for this shell. The checkout and runtime project can contain spaces and Unicode.

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'Nisaba\build-m02'
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
$bin = Join-Path $env:CARGO_TARGET_DIR 'release\nisaba.exe'
& $bin version
& $bin doctor
& $bin readiness --workspace (Get-Location).Path
'{"apples":2,"pears":3}' | & $bin inventory
& $bin evaluate
```

Check that the chosen target path itself has no spaces. With a default target directory, use `target/release/nisaba` or `target\release\nisaba.exe`. The Windows GNU linker flag in [config.toml](../.cargo/config.toml) removes the wall-clock PE timestamp. Keep the toolchain and output layout fixed when comparing hashes. In this Windows GNU build, moving the target directory from before to after the compiler directory in path sort order changed the PE import order and the file hash. Two clean builds matched byte for byte within each layout. See the [release scope](release.md) for platform coverage.

## Commands and scope

| Input | Successful stdout |
|---|---|
| `version`, `--version`, `-V` | `nisaba 0.1.0` as one line. No project arguments. |
| `doctor` | JSON with schema, version, runtime, OS, architecture, readiness, project ID, effective limits, policy flags and capabilities |
| `readiness` | JSON with `schema`, `ready` and `project_id`. Checks scope, config and a local arithmetic self-test only. |
| `inventory` | Read one JSON object to EOF, with exactly `apples` and `pears`, integers from 0 through 1000 each. The example returns `{"schema":1,"total":5}`. |
| `evaluate` | Compute baseline, candidate and safety results for the six frozen NEE examples. Reports the corpus digest and eligibility. Does not change the live ranking policy. |
| `mcp` or `mcp --stdio` | One JSON-RPC response per output line. See below. |

Except for version, the default project is the current directory. Supply one `--workspace <absolute-local-directory>` before or after the command to override it. Each process binds once. No parent search, home config, environment credentials, remote project lookup or RPC to switch projects. The `project_id` is the first 32 lowercase hex digits of SHA-256 over the canonical OS path bytes. This scope hint can change on rename or across platforms. Never use it to authorize access.

Use a trusted local directory with no concurrent path replacement. Roots, relative paths, parent traversal, UNC prefixes and linked ancestors are refused. Windows additionally rejects reparse points, drive-relative paths, device names, alternate stream syntax and trailing dots/spaces. The config must be an ordinary single-link file if present. Metadata and read bounds are checked again on the opened file. These checks do not provide a sandbox against a concurrent privileged writer.

Only `<workspace>/nisaba.toml` is read at launch. Missing fields use [the sample defaults](../config.example.toml). Supply UTF-8, at most 4096 bytes. Unknown fields, duplicate keys, other schemas, network grants and disabling write approval fail closed.

| Key | Default | Allowed |
|---|---|---|
| `schema` | 1 | 1 |
| `security.network` | `"deny"` | `"deny"` |
| `security.require_write_approval` | true | true |
| `execution.timeout_ms` | 2000 | 1–30000 |
| `execution.max_frame_bytes` | 65536 | 4096–65536 |
| `execution.max_files` | 12 | 1–12 |

Exit 0 means command success or orderly MCP EOF. On a terminal error, exit 2 with a JSON diagnostic such as `{"schema":1,"error":"denied"}` on stderr. Stable error names are `invalid`, `unsupported`, `storage`, `conflict`, `denied`, `limit`, `unavailable`, `timeout` and `cancelled`. Input values and absolute paths are omitted from diagnostics.

`doctor` reports `local_inventory`, `mcp_stdio` and `maestro`. In M04, `doctor --memory-host codex` also checks [Nisaba Memory](memory.md) using the isolated helper. Memory is off by default. `python_ast`, `codex_local`, `codex_cloud`, `claude_code`, `gemini_cli` and `native_delegation` remain unsupported. `codex_local` and `claude_code` refer to launching a client from inside the core. The [Claude Code adapter](../integrations/claude/README.md) uses project stdio and keeps authentication in the host. The [Codex adapter](../integrations/codex/README.md) connects in the opposite direction using an authorized project MCP server. `python_required` refers to a separate system interpreter. Network, project execution and telemetry are off. Readiness only covers this core.

## MCP session

A client starts `nisaba mcp --stdio` once per authorized project session and reuses its pipes. Close stdin to drain pending work and exit. Each line is one UTF-8 JSON-RPC 2.0 object. End the line with LF. The server flushes every reply, emits no banners and never sends requests. An example exchange, showing only client messages, follows. Wait for the initialize response and check the selected version before sending the initialized notification.

```jsonl
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"local-check","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"nisaba_doctor","arguments":{}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"nisaba_review","arguments":{"objective":"find tests","files":{"tests/a.py":"def test_add(): pass\n"}}}}
```

- `ping` is available throughout. Initialize exactly once. The server selects a requested version among `2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05`, otherwise offers `2025-11-25`. The only advertised capability is tools with `listChanged=false`. Host-specific compatibility remains untested.
- Use unique integer IDs (signed 64-bit) or strings of at most 256 UTF-8 bytes. Notifications omit the ID. Duplicate JSON keys at any level are refused. Bad JSON, invalid requests, unknown methods and bad method parameters use codes `-32700`, `-32600`, `-32601` and `-32602`. A tool-level refusal sets `result.isError=true`. Successful tool output is one `content` text item containing serialized JSON.
- `nisaba_doctor` and `nisaba_evaluate` accept an empty object. `nisaba_review` takes a nonblank `objective` of at most 512 characters and a `files` map of 1 through `max_files` supplied snippets. The map keys are labels only. No file is opened for a label. Each snippet is limited to 8192 UTF-8 bytes. The serialized internal evidence is limited to 20000 bytes.
- Use case-insensitively unique ASCII labels ending in `.py`, at most 160 bytes, with up to nine slash-separated components. Each component starts with an alphanumeric, contains only alphanumerics, `_`, `-` and `.`, and is at most 100 bytes. Device names, common build/vendor directories and trailing dots are refused. Use synthetic, non-sensitive examples only. Pattern screening can miss secrets and reject harmless text.
- Review returns `execution=false`, `input_bytes` for the internal evidence and `ranked` rows containing `label`, `symbols`, `test_definitions` and `syntax_error_line`. Declaration counting and incomplete assignment detection are line heuristics. They can miss syntax errors or flag valid multiline expressions. No code, prompts or ASTs are returned.
- One scoped worker processes a queue of eight jobs in order. The reader handles `notifications/cancelled` with `params.requestId` for pending tool calls. Cancellation is cooperative. A cancelled call produces no reply if cancellation wins the race. Late and unknown IDs are ignored. Deadlines include parsing and queue time for tools. They cannot interrupt process creation, waiting on stdin or a blocked output pipe. Hosts should bound startup and drain stdout.
- The input bound includes LF. Excess input closes the transport with a terminal limit error. Replies are capped at 65536 bytes. Malformed in-bound requests receive protocol errors without contaminating later frames.

Protocol references for this subset include [lifecycle](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle), [stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports), [tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) and [cancellation](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/cancellation). The [integration transcript](../tests/fixtures/nee-mcp.json) preserves the legacy metadata for comparison.

## Reuse record

Source is the verified local mirror of the archived project at `f1b786ca6a5fe15c07249aa72937aa207cf31102`, including the previously unpublished snapshot. Copyright 2026 nihat1nci, [Apache-2.0](../LICENSE). Modified files carry source notes. See the [reuse notes](release.md#what-carries-over). Local `artifacts/M02/reuse.json` records the original blob IDs and SHA-256 values for 25 inspected inputs, including the four snapshot changes below.

| NEE source | Reuse in this workspace |
|---|---|
| `rust-toolchain.toml`, `Cargo.lock`, `LICENSE` | Identical toolchain and license files. Regenerated the smaller lock offline. All 34 registry versions and checksums match the pinned lock. The only direct dependencies are serde, serde_json, sha2, toml and winapi-util on Windows. |
| `crates/core/src/lib.rs` and `contracts.rs` | Extracted error/result helpers, `identifier!`, `ProjectId` and `V1` into `src/error.rs` and `src/types.rs`. Adapted the digest pattern for project scope. Added cancellation and deadline errors, preserving the closed command set. The current state machine covers stdio only. |
| `crates/core/src/config.rs` and `files.rs` | Reused typed section defaults, strict parsing, local root, ancestor and regular-file checks in the corresponding Rust modules. Limited settings to this runtime. Validate table shapes and read the checked handle with a bound. Excluded creation and storage operations. Cross-checked `src/nisaba_ai/workspace.py`. |
| `crates/core/src/app.rs`, `crates/core/tests/contracts.rs` | Reused `Inventory`, the bounded total and the config rejection test in `src/inventory.rs` and `tests/config.rs`. Reject arrays that Serde would otherwise accept as positional structs. |
| `src/nisaba_ai/mcp.py`, `context.py`, `project_context.py` and `evaluation.py` | Ported the three offline operations, lifecycle, duplicate-key check, label filtering, scoring and safety checks to `src/mcp.rs`, `wire.rs` and `review.rs`. Extracted the six frozen examples into `src/cases.json`. Line analysis keeps Python optional. The candidate scores 6/6 versus 3/6 for the reference on these synthetic cases only. No inference or learning occurs. |
| `tests/fixtures/m01/mcp.json`, `tests/test_mcp.py`, `test_hardening.py`, `test_context.py` | The transcript at `tests/fixtures/nee-mcp.json` is byte-identical. Ported lifecycle, isolation and negative cases to `tests/mcp.rs` and `tests/runtime.rs`. Compare all six replies after decoding nested JSON and accounting for the new version and two truthful tool descriptions. |

Reviewed `crates/core/src/compat.rs`, `crates/platform/src/{lib,windows,unix}.rs` and `src/nisaba_ai/{process,store}.py` for scope. M02 never spawns a worker process or opens a database. Process containment, SQLite migration and WAL handling remain outside this runtime. The new Rust budget and single scoped thread cover cancellation without carrying those dependencies.

The previously unpublished `installer/webui/{session,workspace,maestro}.mjs` and `crates/core/src/cortex/worker/resident.rs` stay in the archive. Their failure cases informed the review of cancellation, scope and unavailable capabilities. The later tests assigned in M01 remain pending. There is no WebUI, model provisioning, resident inference or delegation in this package.
