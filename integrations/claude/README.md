# Nisaba for Claude Code · Windows x64 pre-release

From the verified full ZIP root, run `.\Install-Nisaba.ps1 -Client claude -Workspace 'D:\Work\Example'`. Review the preview and enter `YES` only for a trusted project. Approve the server separately in the client. The following manual steps are for individual adapter operations. See the full kit's `README.txt` for upgrades and rollback.

Nisaba adds a user-invoked Maestro skill and an approved project MCP server. The skill supplies instructions. The Rust core owns planning, bounded repository scans, context selection and project memory. There is no Nisaba daemon, login, embedded Claude client or automatic model call.

## Check the package

Use a trusted local folder outside the project. Verify the ZIP against a trusted copy of its SHA-256 before extraction. The file inventory uses a local signing certificate with no public trust chain or timestamp. Keep all Windows protections and trust settings intact. Use 64-bit Windows PowerShell 5.1 or PowerShell 7.4+. No separate Python or Rust install is needed.

From the extracted v2.0.0-rc.2 directory, run the preview, inspect its path, then run Apply only if you approve.

```powershell
.\integrations\Install-Runtime.ps1
.\integrations\Install-Runtime.ps1 -Action Apply
```

The installer verifies the entry script, signed Rust module and all 37 helper files, stages a fresh per-user version and checks a real MCP connection at its final location. Matching installations are verified and reused. An unexpected file stops installation. Keep the versioned installation in place. The previous release stays available. The host invokes the isolated bundled interpreter and the installed Rust module. Older standalone builds showed slow process creation on this machine. A slow synchronous OS launch can take more than two seconds before the check reports failure. In that case leave the project unchanged.

## Connect one trusted project

Change the project path. The default writes a project skill and a single server entry. Review the JSON preview before applying. Add the same optional switches to both commands.

```powershell
$project = 'D:\Work\Example'
$install = '.\integrations\claude\Install-Nisaba.ps1'
& $install -Workspace $project
& $install -Workspace $project -Action Apply
```

- The files are `.mcp.json` and `.claude/skills/nisaba-v2/SKILL.md`. Invoke `/nisaba-v2` explicitly. The MCP command is absolute and machine-specific. Review these files before sharing your project.
- The default six tools cover readiness, planning, simulation, review, evaluation and context. `-Repository` adds local scanning and per-connection cache reuse. Git execution stays off.
- `-Memory` adds local reads in `claude-local`. Choose `-SharedMemory` instead only to read the same project's approved Codex `codex-local` notes. Use matching workspace paths and a single OS account. Both switches together are rejected. Notes and backups are local and unencrypted. Tool calls cannot approve writes. Review the exact proposal and approve the unchanged digest manually as described in [memory](../../docs/memory.md).
- Open Claude Code inside the project, review workspace trust and the `nisaba_v2` command, and decide whether to approve the server. Check `claude mcp get nisaba_v2`. Pending or denied means stop. The installer grants no trust, plugin permissions, provider access or execution rights.

## Optional native plugin

Use this in place of the project skill. Start with a clean Nisaba configuration or first uninstall the project skill. Set `-Plugin` on both installer commands. This manages only the MCP entry. Keep the extracted marketplace folder available. From the project directory use the real Claude Code CLI to validate, review and then install. These optional CLI commands update project settings and the client's local cache. Back up any existing `.claude/settings.json` before changing it. Stop if the name already exists.

```powershell
$market = 'D:\Tools\Nisaba-v2.0.0-rc.2\integrations\claude'
claude plugin validate $market --strict
claude plugin validate "$market\plugins\nisaba-v2" --strict
claude plugin marketplace add $market --scope project
claude plugin install nisaba-v2@nisaba-local --scope project
claude plugin details nisaba-v2@nisaba-local
```

In a new session invoke `/nisaba-v2:maestro`. The plugin declares one explicit skill. There are no hooks, agents, provider credentials or duplicate plugin servers. Use only the current host's authorized tools. If delegation is unavailable, follow the plan in the current session. A simulated checkpoint resumes only local simulation. Verify any real edits and test results separately.

## Remove or roll back

```powershell
& $install -Workspace $project -Action PreviewUninstall
& $install -Workspace $project -Action Uninstall
```

Uninstall restores the original configuration bytes and removes the managed skill. If files changed, it stops. Compare the new edits against the backup under `%LOCALAPPDATA%\Nisaba\claude-projects\<project hash>` before reconciling manually. Keep that directory private. Runtime versions, notes and backups are retained. With native installation, also run these commands inside the project, removing the marketplace only if no other plugin needs it.

```powershell
claude plugin uninstall nisaba-v2@nisaba-local --scope project
claude plugin marketplace remove nisaba-local --scope project
```

## Evidence and limits

Claude Code 2.1.358 validated both manifests, reported the namespaced skill, enabled and disabled the plugin, and health-checked the approved MCP server. Separate stdio tests used the same server arguments for all eight tools. No provider conversation, model-generated tool selection, live delegation, or cloud execution was tested. The core's `claude_code` capability refers to launching Claude from Nisaba and remains unsupported.

See the official [overview](https://code.claude.com/docs/en/features-overview), [manifest](https://code.claude.com/docs/en/plugins/manifest-reference), [installation](https://code.claude.com/docs/en/plugins/install), [skills](https://code.claude.com/docs/en/skills), [MCP approval](https://code.claude.com/docs/en/mcp), [permissions](https://code.claude.com/docs/en/permissions), [hooks](https://code.claude.com/docs/en/hooks) and [subagents](https://code.claude.com/docs/en/sub-agents).
