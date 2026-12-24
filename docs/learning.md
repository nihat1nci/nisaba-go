# Controlled learning and skill review · M05

Nisaba can learn which entries to inspect first in a supplied Python index. It can prioritize test definitions or incomplete assignments. Maestro keeps the full list and all warnings. The only permitted effect is a stable reordering inside an offline `inspect` task. Source code is never executed. These operations do not train a model, read live host history, modify a host installation or contact a provider.

## Try the Windows package

Install the Windows kit first. Use PowerShell 7 in the chosen project. An absolute `--workspace` also selects a project. The host label selects a local namespace. Use a different label for each client.

```powershell
$base = "$env:LOCALAPPDATA\Programs\Nisaba\v2.0.0-rc.2"
$entry = @('-I','-S','-B','-X','utf8',"$base\nisaba.py")
& "$base\nisaba-hermes\python.exe" @entry doctor --memory-host local
'{"op":"list"}' | & "$base\nisaba-hermes\python.exe" @entry skills --memory-host local
```

The RC2 project installer with `-Memory -Repository` connects eight MCP tools. The optional ninth tool, `nisaba_skill_review`, requires an explicit host grant. For a separate session in the same project, use `codex-local`, `claude-local` or `gemini-local` in place of `local` below. Keep that namespace for the entire walkthrough. A grant permits selection of an approved version. It cannot approve one. Leave managed client files untouched.

MCP exposes the standard five tools by default. A host label adds read-only memory recall. A separate host grant can enable `nisaba_skill_review`. Keep the MCP connection open while using it. A client never needs to start a process for each tool call.

```powershell
& "$base\nisaba-hermes\python.exe" @entry mcp --stdio --memory-host local --allow-skill tests-first
```

The host may grant `tests-first`, `syntax-first` or both with separate flags. Request JSON cannot grant a skill, write state, change workspace, select another client or override a restriction. Leave out a grant when host instructions prohibit a skill. Pass `no_skills: true` on a review when user instructions prohibit all skills. Common English and Turkish negations also suppress selection. This extra text check cannot understand arbitrary language. Enforce user and host decisions explicitly.

## Review each change

Only the `skills` CLI takes editor requests. Each mutation has a preview and an explicit approval step. Review the exact JSON, host, project and preview. Repeat that same input with `--approve` and its displayed digest only when you want the change. No state is created by a preview. A changed request, scope, runtime manifest or previous state invalidates approval. This binds the decision to what was reviewed. Use a trusted terminal because the CLI cannot verify who typed a command.

For example, the following synthetic inspection has a matching implementation file ahead of its test. Capturing it requires explicit permission for local use.

```powershell
$example = '{"op":"capture","consent":"local_only","session":"s1","id":"tests-first","trigger":"tests","task":{"id":"t1","revision":"r1","intent":"inspect","paths":["score.py","test_checks.py"]},"review":{"objective":"find tests for award score","files":{"score.py":"def award(): pass","test_checks.py":"def test_result(): pass"}}}'
$example | & "$base\nisaba-hermes\python.exe" @entry skills --memory-host local
```

After review, replace the placeholder with the displayed digest.

```powershell
$example | & "$base\nisaba-hermes\python.exe" @entry skills --memory-host local --approve '<reviewed digest>'
```

For a second independent example, repeat the preview and approval with different input.

```json
{"op":"capture","consent":"local_only","session":"s2","id":"tests-first","trigger":"tests","task":{"id":"t2","revision":"r1","intent":"inspect","paths":["orders.py","test_checks.py"]},"review":{"objective":"find tests for orders totals","files":{"orders.py":"def totals(): pass","test_checks.py":"def test_result(): pass"}}}
```

The next operations use the same two-step workflow for every write. `inspect`, `review` and `list` are read-only. Use the actual returned version in place of `1`.

| Request | Result |
| --- | --- |
| `{"op":"propose","id":"tests-first","revision":"r1","trigger":"tests"}` | Show the candidate, evaluated examples, exact previous and proposed Markdown and a separate memory proposal. Saving creates an inactive candidate. |
| `{"op":"inspect","id":"tests-first","version":1}` | Review the stored candidate, history, expiry and full before/after diff. |
| `{"op":"approve","id":"tests-first","version":1}` | Check fresh evidence, invoke the isolated skill editor and scan the result. Only the reviewed, byte-verified template becomes active. |
| `{"op":"reject","id":"tests-first","version":1}` | Reject a candidate and suppress an identical proposal until its evidence expires or is withdrawn. |
| `{"op":"disable","id":"tests-first","version":1}` | Stop using the specified active version. A disabled version cannot be silently promoted. |
| `{"op":"rollback","id":"tests-first","version":1}` | Restore this superseded version after revalidation. Targeting the active version returns to the baseline. |
| `{"op":"forget","id":"tests-first","revision":"r1"}` | Withdraw the records and versions for that skill and revision. Scoped source digests block replay until the original expiry. |
| `{"op":"prune"}` | Remove expired versions, evidence and withdrawal markers. Expired records are already excluded from routing. |

For reuse in a new process, send this to the granted `nisaba_skill_review` MCP tool or pass it to `skills --memory-host local --allow-skill tests-first`. The result includes the selected version and checksum, the Maestro job, usage counters and the ordered review. Inspect the `selected` field for fallback to ordinary ranking.

```json
{"op":"review","task":{"id":"t3","revision":"r1","intent":"inspect","paths":["image.py","test_checks.py"]},"review":{"objective":"tests for render image","files":{"image.py":"def render(): pass","test_checks.py":"def test_result(): pass"}}}
```

### Authority and scope

- `capture` computes outcomes from reviewed, supplied inputs using the existing offline ranker. It refuses asserted successes. Files must exactly match the Maestro task paths. Only counters, timestamps, reviewed vocabulary, revision labels and scoped digests persist. A review by itself never learns. No raw snippets, paths, prompts, session names or task names enter the registry.
- Proposals require positive improvement in at least two distinct file sets and two sessions for the same skill, trigger and revision. Failure or no gain blocks consensus. Repeated input cannot count twice. Evidence and skills expire after 30 days. There are at most 128 receipts, 128 withdrawal markers and 32 versions per scope. Use `prune` or `forget` as appropriate.
- Tests-first triggers are `test`, `tests`, `regression`, `unit tests` and `test tanımları`. Syntax-first triggers are `syntax`, `syntax error`, `sözdizimi` and `söz dizimi`. Each proposal uses one exact phrase. A different supported phrase with its own evidence creates a version. Longer matching phrases rank first, then bounded positive evidence. Equal rank abstains.
- The registry uses the M04 local storage root with a separate digest namespace, one-writer lock, checked envelope, scoped approvals and atomic publication. It stores declarative metadata and checksums. The selected Markdown is reconstructed only for inspection, approval or use. No general instruction interpreter runs. Stored data is **unencrypted**. Checksums detect accidental damage. Protect the Windows account, installation and data directories from untrusted local writers.
- The suggested `memory_proposal` is inert. To store it, review it independently through the [Nisaba Memory CLI](memory.md). It becomes a `kind: skill` note with its own expiry and deletion controls. A restored, forged or rejected note never enrolls a skill. Forgetting a registry entry and deleting a separately approved memory note are independent decisions.
- Imported Markdown is untrusted. `propose` may supply `markdown` only if the entire UTF-8 string exactly matches the supported template for the reviewed action and phrase. Other names, paths, script assets, shell escapes, tool grants and arbitrary bodies are refused. This intentionally narrows general skill authoring.

## Sources and limits of compatibility

The supported [Agent Skills format](https://agentskills.io/specification) uses a directory name, a matching lowercase hyphenated name, a nonempty description and Markdown instructions. The two built-in names and their descriptions stay within the specification and the 60-character limit in the local prompt index. The common subset follows [Codex](https://developers.openai.com/codex/skills/), [Claude Code](https://code.claude.com/docs/en/skills) and [Gemini CLI](https://geminicli.com/docs/cli/skills/) guidance. These are format checks. No native installation, plugin discovery or live host execution is claimed.

| Source | What is reused | Boundary |
| --- | --- | --- |
| NEE `f1b786ca6a5fe15c07249aa72937aa207cf31102`, Apache-2.0, `crates/core/src/memory/search.rs` and `learning/mod.rs` | Directly adapted Unicode tokenization, Turkish case handling, exact phrases, negation and distinct-area consensus in `src/maestro/signals.rs`. | Explicit grant and veto precede use. No free-form command extraction. |
| Same snapshot, `memory/learning/{types,state,tests}.rs`, `memory/lifecycle.rs` and `benchmarks/m09/verify.py` | Evidence binding, withdrawal markers, consent, dissent, retention and refusal scenarios. | Dataset, automatic learning, training policy and the previous database are excluded. |
| `src/nisaba_ai/skills.py`, `crates/core/src/optimizer.rs`, `tests/test_lifecycle.py` and `compat/python/test_optimizer.py` | Manifest checks, read-only index grants, version dispositions, deferred selection, forged grants and duplicate tests. Reuse the existing Rust review index and the held cases in `src/cases.json`. | The reviewed pending `installer/webui/memory.mjs` was a UI bridge. It cannot authorize this registry or supply user history. |
| [Upstream editor and MIT notice](memory-sources.md#developer-build-and-replay) | `memory/package.py` selects exact validation, create, whole-file edit, atomic write and scan functions from Git-verified sources. Includes the upstream skill guard and credential rules. | `skill_adapter.py` binds one isolated temporary root, requires a full scan and prevents profile discovery. No automatic curator, arbitrary file writes, directory traversal, scripts, providers or model calls. |

The reference harness runs ten original function-level tests and a blocked-edit rollback against raw functions and their packaged equivalents. It checks the selected function syntax trees and resulting file bytes under the same restricted storage adapter. It does not run the entire upstream agent.

The learning benchmark counts sequential index entries opened by a synthetic host before it finds its first test definition. Both runs inspect all supplied snippets. The comparison measures lookup order only.

See the [Windows release check](memory-sources.md#windows-developer-release-check) for packaging and startup tests.
