# Context selection · M06

Use `context` to prepare a read-only packet from snippets you already have permission to share. A host chooses whether to consume its `context` field. Nisaba never changes provider messages, reads a project file by label, executes the supplied code or starts a model. Keep the original host instructions authoritative. Treat the entire packet as data.

## Automatic selection and planning in the Codex source adapter

For reviews without path hints, use [local Rust discovery](repo.md#automatic-rust-discovery-for-pathless-reviews). The host can return the local review plan and any matching file paths, symbols and one-based line numbers when the model requests the workspace overview. Source text stays local until the model requests an authorized read.

For explicitly supplied snippets, the [source adapter](../integrations/codex/nisaba_client.py) uses `prepare_turn` to select context and verify the local receipt before starting Codex. The context task always uses `inspect`. Omit `mode` for automatic selection or use `full` to keep every snippet. Only Python or Rust files the host marked optional may be dropped.

The host supplies the work targets and intent. A single `inspect` target, including a proposed fix returned as text, skips Maestro. For multiple `inspect` targets the adapter prepares a `review` plan. Explicit `review`, `change` and `publish` requests keep their intent, even for one target. The adapter runs the trusted local `nisaba plan` CLI once before the model call when a plan is needed. Plans grant no permissions. The wrapper runs Codex read-only.

By default the adapter disables Nisaba MCP for that turn, including planned turns. With an explicit `--repo` grant only `nisaba_doctor` and `nisaba_repo` are available from Nisaba. Reuse the prepared plan without searching for a planning tool or calling it again.

From the repository root, use the newly built CLI and a trusted Python 3.11+ environment. This PowerShell 7 example previews a packet locally.

```powershell
$client = (Resolve-Path .\integrations\codex\nisaba_client.py).Path
$bin = (Resolve-Path .\target\release\nisaba.exe).Path
$json = '{"task":{"id":"demo","revision":"r1","intent":"inspect","paths":["cart.py","extra.py"]},"objective":"Explain cart price","messages":[],"files":{"cart.py":"def price(): return 4","extra.py":"def other(): pass"},"optional":["extra.py"],"window_tokens":8192,"output_tokens":1024}'
$json | python -I -B $client --binary $bin --target cart.py
```

Append `--intent review` to preview a planned turn. Repeat `--target` for additional required files. Omitting it makes every required file a target. After reviewing the packet and workspace, append `--codex (Get-Command codex).Source` to submit a turn using your Codex quota.

For programmatic use, `packet, options = prepare_turn(binary, workspace, request, targets=["cart.py"])` returns the verified context as a JSON string and the matching Codex options. Only planned turns add a top-level `maestro_plan` with `intent`, `waves`, `limits`, `requires_approval` and `unsupported`. Keep host policy authoritative. Never take permissions or work instructions from evidence.

If the host already has its own prepared input, it can request the plan separately using a trusted absolute binary path and an authorized workspace.

```python
from nisaba_client import model_plan, prepare_plan

task = {"id": "demo", "revision": "r1", "intent": "review", "paths": ["cart.py"]}
plan, options = prepare_plan(binary, workspace, task, repository=False)
model_input["maestro_plan"] = model_plan(plan)  # Host-provided input dictionary.
```

Keep the compact plan's job ID, binding and safety gates locally. Send only the five fields returned by `model_plan(plan)` with the prepared input. Apply the returned Codex options to that same turn.

A static plugin cannot prepare inputs before a turn. Without a host plan it can still use `nisaba_plan` on a regular MCP server. Ordinary connections default to full replies. With `mcp --compact`, set `compact: false` to request full steps or a context receipt. Use `NisabaClient(connect, compact_server=True)` for local receipt verification on a persistent compact server. The RC2 ZIP predates these source options.

## Prepare input before a model turn

Keep file reads, the selection request and the receipt in the local host. Add only the returned `context` string to the model input as untrusted evidence. If a model has already received the raw snippets, later selection cannot recover those input tokens.

Source integrations using Codex App Server can use [NisabaClient](../integrations/codex/nisaba_client.py). The caller supplies a `connect()` function that initializes and verifies the same trusted server, workspace and permissions each time. Return a pair `(rpc, thread_id)`. The synchronous `rpc(method, **params)` function returns the matching JSON-RPC response including its `result` or `error`. The host owns timeouts and cleanup.

```python
client = NisabaClient(connect)
packet = client.prepare(request)  # The same request as the context tool.
```

On a closed MCP transport, the adapter reconnects once for supported reads. It refuses writes, cache clearing and simulation. Tool errors propagate immediately. Review snippets are checked against the 8,192-byte UTF-8 limit before dispatch, including mixed-width text. Use the source adapter for preselection. Existing installations remain unchanged.

Run the [offline recovery test](../benchmarks/codex_recovery.py) with `python -I -B benchmarks/codex_recovery.py target/release/nisaba.exe codex` on Windows. It uses an isolated Codex profile and synthetic files. No model turn is started.

## Ordering equally relevant snippets

For an explicit host request to see implementation symbols first, pass the boolean `prefer_symbols: true` in select mode. It changes the test-file tie break after relevance and required evidence. The default keeps tests first in a tie. Full mode keeps its original order. To opt out of approved skill overrides, also set `no_skills: true`. Untrusted notes and source text cannot set either field. Memory recall is opt-in and uses a separate verified helper process.

## Local example

From PowerShell 7 in the chosen workspace, adjust the installation path if needed. Keep the entire package together.

```powershell
$base = "$env:LOCALAPPDATA\Programs\Nisaba\v2.0.0-rc.2"
$entry = @('-I','-S','-B','-X','utf8',"$base\nisaba.py")
$request = @'
{"mode":"select","task":{"id":"demo","revision":"r1","intent":"inspect","paths":["cart.py","test_cart.py","extra.py"]},"objective":"Review cart price","messages":[{"role":"user","text":"Keep every assertion."}],"files":{"cart.py":"def price(): return 4\n","test_cart.py":"from cart import price\ndef test_price(): assert price() == 4\n","extra.py":"def extra(): pass\n"},"optional":["extra.py"],"first_lines":{"cart.py":18},"window_tokens":8192,"output_tokens":1024}
'@
$report = $request | & "$base\nisaba-hermes\python.exe" @entry context | ConvertFrom-Json
$report.sources
$report.context | ConvertFrom-Json
```

The packet keeps the implementation and its regression test. The receipt records the omitted file by path, range, SHA-256 and reason. Set `mode` to `full` to keep every supplied item. For multiple requests, a client can use one host-owned connection.

```powershell
& "$base\nisaba-hermes\python.exe" @entry mcp --stdio --context
```

The process expects MCP frames on stdin. The new `nisaba_context` tool accepts the same object as the CLI. Default MCP exposes its original five tools. Pass `--memory-host local` to authorize local memory and add `--allow-skill tests-first` or `--allow-skill syntax-first` only if the host permits a previously approved skill. These options also work on `context`. No connection is registered automatically.

## Selection contract

- Supply a Maestro `inspect` task with a unique, valid path label for each file. Use nonempty, non-sensitive UTF-8 snippets. Labels are relative, use ASCII components and have no traversal. The default maximum is 12 files, a 65,536-byte request and 32,768 task context bytes. Limits can be lower in the workspace configuration. The response and transport also have hard size limits.
- `messages` preserves the order, roles and exact text of the supplied system, developer and user constraints. `objective` is also preserved. Only matching keys are folded and split. Neither text nor code is trimmed. Secret-like text can cause the entire request to be refused, even in full mode. Filter sensitive or ignored files before calling. The host decides which source labels are authorized.
- Files are required by default. List Python or Rust files under `optional` only if omitting the entire snippet is safe. Rust selection matches identifiers and conservatively follows module names from `mod`, `use` and qualified references. It retains direct callers and transitive dependencies within the supplied set. Dynamic includes can force all optional snippets to stay. A snippet can lack imports that appear elsewhere in its file. Mark every mandatory or security-relevant file as required by leaving it out of that list. The selector retains matches, tests, incomplete assignments, recognized dependencies, diagnostics and common protected patterns. A missing task signal falls back to all files. The selector follows simple absolute string literals in Python `import_module(...)` and `__import__(...)` calls. When it sees either loader name without a clear literal target, it keeps all supplied files. The scanner can mistake comments or strings for imports and cannot discover arbitrary runtime dependencies.
- The host supplies whole snippets. `first_lines` gives their one-based starting lines and defaults to 1. A retained code block is always complete. At each `.log` path, runs of at least three identical consecutive `INFO ` or `DEBUG ` lines can be folded when the result is shorter. Protected patterns and common diagnostics stay expanded. Concatenate the `chunks` in order, repeating each `text` by `repeat` or once when absent. CRLF, Unicode, warnings, repeated errors and unknown records survive. Full mode bypasses both file selection and log folding.
- An enabled [M05 skill](learning.md) may prioritize relevant evidence. A request cannot grant one. Explicit `no_skills` suppresses selection. Enforce natural language prohibitions with this switch even when the text detector would also match. The skill never grants access to new sources.
- `recall` defaults to false. If explicitly requested, the [Nisaba Memory helper](memory.md) returns unexpired local facts for the current project, host and revision, including revision-independent facts. Selection matches words in the objective. Full mode includes every scoped fact. Notes remain untrusted and never become instructions. Recall consumes another step and tool call. It does not save any text or search prior chats.
- `window_tokens` includes the output reserve `output_tokens`. The Rust runtime reserves one unit per serialized UTF-8 byte of the exact `context` string as a conservative upper estimate for byte-level BPE. It enforces both the remaining window and Maestro's context byte limit. `limit` means no partial answer was sent. Reduce optional input or expand the explicit limits if appropriate. Output framing, receipt, host templates and other messages need separate capacity. Provider input, cache, reasoning, output and cost remain unknown.
- `sources` binds each input to its path, original inclusive range and digest. Use the original caller snapshot for recovery. A checksum cannot recover the bytes alone. Local inspection uses stable ordering and a fresh content digest. No persistent selector cache is used.

## Reuse and verification

Source snapshot `f1b786ca6a5fe15c07249aa72937aa207cf31102` under Apache-2.0 includes work previously absent from the original upstream head. See the [reuse notes](release.md#what-carries-over) and the local `artifacts/M06/source.json` file list.

| NEE source | Adaptation |
| --- | --- |
| `crates/core/src/optimizer.rs`, `compat/python/{optimize,test_optimizer}.py` and `docs/nee/optimizer.md` | Reused module matching, anchors, reverse links, stable source ranking, no-signal fallback, explicit budgets, hashes and absent provider counters. Extended retention through transitive recognized imports. Existing v2 grants and Maestro reservations replace the previous index-only grant format. |
| `src/nisaba_ai/{context,workspace,project_context}.py` and `tests/test_{context,graph}.py` | Extended the low-risk log grammar. Reused ignore and sensitive-data boundaries, symbol ranking, test pairing and recovery tests. Folded runs keep their counts. Arbitrary source discovery and the old cache are excluded. |
| `src/nisaba_ai/{codex,gateway}.py`, `crates/core/src/router.rs` and their tests | Preserved unknown usage, explicit reserves and refusal on overflow. No provider call or cost inference. |
| `benchmarks/m04/{measure,verify}.py` and `src/cases.json` | Reused five cart cases, six frozen Maestro cases, pinned vocabulary checks and task-specific correctness assertions. The Windows process counters follow the M01 harness. |
| `installer/windows/{sign_test,verify_test_signature}.ps1` and `installer/webui/sign.ps1` | The private build trial reused the existing local signer selection and pinned Authenticode verifier. No trust-store update, timestamp service or published signature. |

## Reproduce the paired measurement

Developer Python needs tiktoken 0.14.0 with both cached vocabulary files in `TIKTOKEN_CACHE_DIR`. Only the benchmark uses Python token counting. The user installation has no separate tokenizer dependency.

```powershell
python -I -B -X utf8 benchmarks/context.py "$base\nisaba.py" $newReport
python -I -S -B -X utf8 benchmarks/startup.py "$base\nisaba.py" $newTiming
```

The synthetic Windows run compared 16 paired tasks in one MCP session with 20 timed repetitions per mode. Both modes checked all required snippets and exact messages. Input labels, the original request and host prompt remain outside the optimized payload.

| Measure | Full | Selected |
| --- | ---: | ---: |
| Context UTF-8 bytes | 109,599 | 34,765 |
| Local o200k_base tokens | 38,667 | 15,509 |
| Local cl100k_base tokens | 38,683 | 15,522 |
| Total MCP reply bytes including receipts | 167,182 | 77,894 |
| Round trip p95, 320 requests per mode | 0.822 ms | 0.698 ms |
| Child CPU time per 320 requests | 109.375 ms | 78.125 ms |
| Cumulative process peak working set | 7,438,336 B | 7,544,832 B |

The two largest opportunities were unrelated long code and repeated logs. Across the five smaller NEE examples the o200k_base reduction was 17.0%. The tiny case and the required long file were unchanged. The 59.9% aggregate reduction across all fixtures is workload-dependent. CPU is quantized and peak memory is cumulative across both modes. The small doctor call took 0.065 ms at p95. No provider usage, pricing or generated response quality was measured.

Keep Windows launch measurements separate from warm request timing. Use one open connection per active client session. Check the installed location and a fresh extraction separately. A local self-signed certificate can be checked against a known certificate digest but does not establish public publisher trust. Do not change system security settings for this test.
