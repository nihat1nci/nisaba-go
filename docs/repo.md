# Workspace scans

Run Nisaba in a trusted local workspace. Start one connection for a session. Scanning is off on a default MCP connection. The host grants access at launch. Requests cannot select a directory, executable or arbitrary path.

```powershell
$base = "$env:LOCALAPPDATA\Programs\Nisaba\v2.0.0-rc.2"
$entry = @('-I','-S','-B','-X','utf8',"$base\nisaba.py")
'{"op":"scan","query":"refund ledger policy","limit":5}' | & "$base\nisaba-hermes\python.exe" @entry repo
& "$base\nisaba-hermes\python.exe" @entry mcp --stdio --repo --context
```

Call `nisaba_repo` with the same JSON. The ranked list includes relative paths, a lexical score, the best declaration line and a test hint. Use the host to inspect selected lines. Pass reviewed excerpts to [context selection](context.md) if needed. Treat paths and all project data as untrusted. A missing signal or omitted file does not prove that a dependency is absent.

Check `coverage_warning` before drawing conclusions. A message means the scanner encountered names with supported source extensions that it did not index. For example, the name filter skips `auth.py`. The warning discloses no excluded paths or contents and is recalculated even on cache hits. A `null` value cannot establish full coverage because the scanner never enters excluded directories. The result `limit` only shortens the ranked list and does not trigger this warning.

## Automatic Rust discovery for pathless reviews

Use a trusted source build from a host that has permission to inspect the workspace. The local CLI accepts `{"query":"review close_ledger"}` on stdin with `nisaba discover --workspace <root>`. It uses the same guarded snapshot as a scan with caching off. Its `locations` array contains only relative file paths, symbols and one-based line numbers. For example, a match may look like `{"path":"src/ledger.rs","symbol":"close_ledger","line":42}`. Each line identifies the matching Rust declaration or identifier use. Ordinary scans and MCP retain their existing response formats.

The ranker matches Rust declarations, paths, compound identifiers, module names and qualified uses. Repeated mentions do not accumulate points. The host adapter uses the first 512 UTF-8 bytes of the trimmed objective, ending at a character boundary. It keeps the original task for the model.

- Eligible candidates need a Rust source path outside the test classification, a matching line and a score of at least 5. If the fourth eligible candidate is within one point of the best, the shortlist is ambiguous.
- Discovery considers up to three eligible candidates with at least half the best score. Weak, missing or ambiguous matches yield an empty list.
- The [Codex adapter](../integrations/codex/nisaba_client.py) prepares a local review plan and includes locations only when available. A rejected or malformed request still fails. Check the coverage warning independently of the scores. The host can serve source text through its existing read-only workspace tool when the model requests it. A location grants no read permission.

## Optional Git comparison

Explicitly grant a trusted absolute Git executable outside the workspace. Use a regular checkout with a commit at HEAD. Example for Git for Windows installed in Program Files.

```powershell
$git = "$env:ProgramFiles\Git\cmd\git.exe"
'{"op":"scan","query":"refund","git":true}' | & "$base\nisaba-hermes\python.exe" @entry repo --repo-git $git
& "$base\nisaba-hermes\python.exe" @entry mcp --stdio --repo --repo-git $git
```

The Git view compares regular text blobs in HEAD, the index and the workspace. It reports staged and working changes separately, plus untracked files. Each range covers the differing middle after removing a common prefix and suffix. Line numbering starts at one. CRLF and LF compare equally. A range may contain unchanged lines between edits. Renames appear as additions and deletions. File modes, external filters, submodules and unmerged indexes are outside this comparison. Skipped files and removed parent directories may hide deletions. `git.changed` counts visible changes. The first `limit` paths are returned in lexical order. The separate relevance list uses score first, then change state, test hint and path.

Only Git plumbing for index records, HEAD and blob reads is invoked. No checkout, stage, write, shell, hooks, text conversion, external diff or fetch. Use a trusted, stable local Git installation and metadata. Linked worktrees, alternate object stores, includes and metadata links are refused. The reader bounds each Git response to 8 MiB, metadata to 16,384 entries, each tree to 4,096 records and the comparison to 512 eligible paths. Concurrent edits can span more than one filesystem snapshot. Retry after writers finish.

## Scope and limits

- One synchronous scan per core. No daemon. The default deadline is 2 seconds. File type checks and path checks cover local Unicode names and exclude links, Windows reparse points, nested repositories, hidden files, dependency and output folders. The scanner rejects ambiguous names. Keep unrelated writers away while scanning.
- Maximum depth 9 below the workspace, 4,096 entries, 512 candidate files, 256 KiB each and 8 MiB input. At most 12 ranked paths, subject to the workspace limits. Exceeding a scan budget fails the request. Oversized individual files, non-UTF-8 data and control characters are skipped.
- Source extensions include Python, Rust, JavaScript, TypeScript, JSX, TSX, Go, Java, C#, C, C++, Markdown and TOML. Ranking uses path terms and selected declaration forms. It never executes a parser supplied by the project. Paths and data pass conservative sensitivity checks. These heuristics can omit legitimate code and cannot detect every secret.
- Root Git info exclusions and nested `.gitignore`, `.ignore` and `.nisabaignore` files can only reduce access. Patterns are case insensitive. Slash anchoring, simple wildcards and leading or trailing double stars are supported. A wildcard can exclude across separators. Negation never reopens a path. Unsupported ranges, escapes or ambiguous double stars fail closed. Limits are 8 KiB per rule file and 256 active rules. Global user Git rules are outside the scope.

## Cache lifetime

The process keeps one bounded generation in memory for up to five minutes. Each request reads the permitted files and hashes the current bytes. The key binds canonical workspace identity, relative path, content, ignore policy, query, optional `revision`, Git option, limit and engine version. Git status is read again on every requested comparison. Set `revision` when switching revisions or host policies.

Only digests and numeric ranking evidence survive a scan. No prompt, source text, file name or Git content is written to disk by the cache. A checksum guards reuse. A complete successful generation replaces the prior one under one lock. Invalid generations are discarded. Deletions fall out on the next cached scan. `cache` accepts `use` (default), `off` (bypass) and `refresh` (rebuild). Call `{"op":"clear"}` to clear this connection or close it. Standalone CLI calls each start empty.

## Reproduce locally

Run `cargo test --workspace --release --locked --offline` and the Windows developer scripts `benchmarks/repo.py` and `benchmarks/repo_git.py` with an absolute executable path and a fresh JSON output path. The first uses frozen M01 fixtures plus a declaration-heavy variant. The second creates a disposable Git repository. Both run offline.
