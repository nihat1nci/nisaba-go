# Nisaba Memory

Windows x64 supports opt-in project notes, preferences, separate skill proposals and search over explicitly supplied transcripts. Each request runs a short-lived local helper. The isolated interpreter loads Rust for the default CLI and MCP handshake. Only explicit memory operations launch a helper. Users need no separate Python installation, account, network, background service or model. The helper has no host conversation importer. Host names select local namespaces and do not sign in to a service.

## Use

Keep the full installation together in a trusted directory. Use PowerShell 7 and run from the intended project or supply an absolute `--workspace`. Pick a different host label for every application. Use 1–48 lowercase ASCII letters, digits or hyphens, starting with a letter.

```powershell
$base = "$env:LOCALAPPDATA\Programs\Nisaba\v2.0.0-rc.2"
$entry = @('-I','-S','-B','-X','utf8',"$base\nisaba.py")
& "$base\nisaba-hermes\python.exe" @entry doctor --memory-host codex
'{"op":"read"}' | & "$base\nisaba-hermes\python.exe" @entry memory --memory-host codex
$note = '{"op":"add","kind":"fact","session":"s1","days":30,"text":"Tests use SQLite"}'
$note | & "$base\nisaba-hermes\python.exe" @entry memory --memory-host codex
```

Review the exact input, host, project and requested operation. The first write request returns `approval_required` without persisting data. Only after deciding to approve, send the same JSON and paste the returned digest for `--approve`.

```powershell
$note | & "$base\nisaba-hermes\python.exe" @entry memory --memory-host codex --approve '<reviewed digest>'
'{"op":"read","kind":"fact"}' | & "$base\nisaba-hermes\python.exe" @entry memory --memory-host codex
& "$base\nisaba-hermes\python.exe" @entry mcp --stdio --memory-host codex
```

Default MCP still lists five tools. The optional `nisaba_memory` tool accepts only `read` and `search`. Every result is untrusted data. It confers no permission, is never inserted into a system prompt and cannot change routing or run skills. MCP cannot select a directory, profile or host, pass an approval, export data or write. The CLI approval binds the parsed request, scope, runtime manifest and previous state. It prevents stale or changed proposals. It cannot authenticate the person operating a terminal. Protect local command execution and the OS account.

## JSON contract

One UTF-8 object on stdin. Replies contain `data` and `trust: untrusted_data`. Failures return a short error code on stderr. Successful write previews contain only the operation, scope identifiers and approval hash. Commands with data avoid logging content.

| Operation | Fields and behavior |
| --- | --- |
| `status` | Checks the active package and state. Returns storage schema and counts, including expired rows until pruning. |
| `add` | `kind` is `fact`, `preference` or `skill`. Include `session` and `text`. Optional `revision` and `days`. Returns `id` and `unchanged`. Identical entries share a content ID within each note store. |
| `read` | Optional `kind` and `revision`. Default includes facts and preferences. Skill proposals require explicit `kind: skill`. An explicit revision returns matching and unversioned entries. Omitting a revision allows all revisions in this scope. |
| `update`, `delete` | Supply the full `id`. Update also takes `text` and returns the new content ID. The original session and expiry stay attached. Stale IDs fail. |
| `record` | Supply `session`, optional `revision` and `days`, and a complete `messages` array. Each entry has `role` (`user` or `assistant`), `content` and optionally Unix `timestamp` in seconds. Repeating the batch is idempotent. A changed batch with the same ID conflicts. |
| `search` | Supply `query`, optionally `limit` (1–10), `sort` (`relevance`, `newest`, `oldest`), `role_filter`, `current_session_id` or `revision`. Returns ordered search results and scoped source metadata. |
| `delete_session`, `prune` | Delete the named `session` from local memory or remove expired items. Notes referencing a removed session persist independently until explicitly removed or expired. |
| `export`, `import` | Export returns `data.archive` with scoped logical records and checksum. Keep exports private. Pass that object as `archive` to import into empty storage. Transcripts and notes replay through native APIs. Raw SQLite, file names and external profiles are never import formats. |
| `restore` | Explicitly replaces the current scope with a checked, same-scope `archive`. Useful after damage. Review the replacement before approval. There is no automatic rollback copy of deleted private notes. |
| `migrate` | Explicitly upgrades the Nisaba v1 envelope fixture by adding missing revision metadata to produce schema 2. This does not import the NEE database or an external profile. |

```json
{"op":"record","session":"s1","messages":[{"role":"user","content":"How does the local index work?"},{"role":"assistant","content":"The transcript index uses SQLite FTS5."}]}
```

```json
{"op":"search","query":"index","sort":"relevance","current_session_id":"s2","limit":3}
```

Session and revision labels allow 1–64 ASCII alphanumerics, hyphens and underscores with an alphanumeric first character. `any` is the default revision. Text must be single-line, trimmed and pass the inherited NEE controls, the local threat scan and forced redaction check. Suspected credentials, instructions for overriding controls and content changed by redaction are refused. Filtering cannot guarantee detection of every secret. Avoid providing sensitive material. No silent capture, summarization, provider acquisition, external embeddings, telemetry or model calls.

## Persistence and limits

The trusted local account supplies `LOCALAPPDATA`. Each distinct user data root, canonical project identity and host label selects one digest directory under `%LOCALAPPDATA%\Nisaba\memory`. Moving a project or changing labels changes the selected scope. The sole durable data file, `state.json`, holds native UTF-8 `MEMORY.md` and `USER.md` content, the SQLite image with its original search indexes, and provenance keyed by content ID or session ID. No second searchable database. The checksum detects damage. Records are **unencrypted** and depend on private Windows directory permissions. The checksum and host labels do not provide protection from software running as the same user.

Rust checks file types, links, sizes, duplicate JSON keys and all package hashes. A bounded version-1 stdio exchange carries a header and private working copy. The fixed executable runs with isolated imports, an empty inherited environment except for system and temporary paths, no shell, and a new temporary home. On Windows the worker uses a unique child of the validated local profile's Temp directory. In a fresh profile without that directory it uses a unique child of the profile itself. A linked or invalid Temp directory blocks the request. The host's TMP and TEMP values cannot redirect the worker into a build tree. A Python audit hook rejects outbound sockets, subprocesses and out-of-scope file operations. This is defense in depth for trusted pinned code, not an OS sandbox. Requests run under the normal cancellation and time budget. The parent reaps the helper and attempts cleanup on exit. An abrupt OS or parent failure can leave temporary working files. A writer rechecks the original bytes under an exclusive file lock before publishing a flushed file by same-directory rename. Failures before publication leave the prior state intact. Checksums, SQLite quick checks and metadata validation refuse damaged data. A reader can finish against the complete preceding snapshot.

| Default or cap | Value |
| --- | --- |
| Main request and response ceiling | 65,536 bytes, subject to a lower local configuration |
| Single request time budget | 2,000 ms by default, configurable with `execution.timeout_ms` up to 30,000 |
| Notes | 64 total. Project notes and proposals share 2,200 characters. User preferences have 1,375 characters. |
| Transcripts | 16 sessions, 128 messages total, 8,192 characters per text, 256 per query |
| Retention | 30 days by default, 1–365 allowed. Expired content is filtered from reads, searches and export. Use `prune` to remove it from storage. |
| Logical export and state | 48,000 bytes of canonical export JSON, 4 MiB maximum state. A lower configured request limit may require restoring with the default limit. |

## Further reading

See [source review, compatibility and build instructions](memory-sources.md) for the tested memory operations and their limits.
