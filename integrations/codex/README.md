# Nisaba for Codex · Windows x64 pre-release

From the verified full ZIP root, run `.\Install-Nisaba.ps1 -Client codex -Workspace 'D:\Work\Example'`. Review the preview and enter `YES` only for a trusted project. Approve the server separately in the client. The following manual steps are for individual adapter operations. See the full kit's `README.txt` for upgrades and rollback.

This package connects Codex to one verified local Nisaba core. Open it only in a trusted location. The project installer uses 64-bit Windows PowerShell 5.1 or PowerShell 7.4+. It never changes your personal Codex profile, approves project trust, registers hooks or starts a model.

## Before you install

- Use the v2.0.0-rc.2 full ZIP. From its root, inspect `integrations/Install-Runtime.ps1` and run it with `-Action Apply` after approval. The project script defaults to that installation. The standalone Codex adapter contains only the integration. Earlier M07 and M09 deployments are accepted only with an explicit pinned `-Runtime` path.
- The v2.0.0-rc.2 interpreter, entry script and Rust module are checked before changing project settings. A local test signature does not establish public publisher trust.
- Verify the ZIP against the separate release checksum before extraction. Keep the plugin directory intact if you use it as a marketplace. Use an absolute workspace path. Do not commit generated machine-specific project settings. Review project changes before accepting trust in Codex. Managed policy still applies.

## Project skill and MCP

From `integrations/codex` in the full kit or the standalone adapter directory, preview and apply to one trusted project. Here the example opts into both project scanning and local memory.

```powershell
$project = 'D:\Work\example'
.\Install-Nisaba.ps1 -Workspace $project -Memory -Repository
.\Install-Nisaba.ps1 -Workspace $project -Memory -Repository -Action Apply
```

The default without either switch provides six tools for readiness, planning, simulation, review, evaluation and context. `-Memory` adds read and search for the `codex-local` namespace. `-Repository` adds bounded file ranking and a session cache. The project grants no Git executable. Both options are explicit. You can supply `-Runtime` with the absolute path to the pinned installed entry script. A second matching apply returns `present`. Use `-Action Upgrade` to change options and `-Action Rollback` to restore the prior installation.

Reopen a trusted project in Codex. Invoke `$nisaba-v2` and ask for a readiness check. An actual model turn may consume your normal Codex allowance. The local test suite calls the host protocol without a model turn. A skill alone provides instructions. The tools need a working local server. The Rust doctor's `codex_local` capability describes embedded client dispatch, which remains disabled. The host owns this connection.

## Native plugin option

Use this instead of a second copy of the project skill. This optional path registers the marketplace and plugin in the selected Codex profile. Review that profile first. The plugin contains skill instructions only. The project's MCP configuration binds one workspace to the absolute command and argument vector.

```powershell
codex plugin marketplace add (Get-Location).Path
codex plugin add nisaba-v2@nisaba-local
.\Install-Nisaba.ps1 -Workspace $project -Plugin -Memory -Repository
.\Install-Nisaba.ps1 -Workspace $project -Plugin -Memory -Repository -Action Apply
```

The tested CLI lists the skill as `nisaba-v2:nisaba-v2` in plugin mode. Trust is separate from plugin installation. A disabled plugin cannot supply that skill. The independent project MCP entry remains until you uninstall it. Keep one host connection open per project.

## Approvals and recovery

Treat source code and tool responses as untrusted. The host decides whether real edits or tests may run. Simulation uses a direct step for inspection or five review roles. It never delegates to another agent. Memory proposals and checkpoint writes require the separate installed CLI, the same workspace and the user's explicit decision. Follow the bundled skill instructions. A read-only MCP call cannot approve a write. Never infer billing or usage from absent fields.

## Remove or recover

```powershell
.\Install-Nisaba.ps1 -Workspace $project -Action PreviewUninstall
.\Install-Nisaba.ps1 -Workspace $project -Action Uninstall
```

For the optional native installation only, use `codex plugin remove nisaba-v2@nisaba-local` and `codex plugin marketplace remove nisaba-local` when the selected profile no longer needs them. The installer restores the prior project configuration byte for byte or removes the new file. It leaves unrelated files, empty directories, memory and checkpoints alone.

An existing managed file with local edits stops uninstall. Review the differences before restoring the managed version and retrying. Backups and the receipt stay under the account's `%LOCALAPPDATA%\Nisaba\codex-projects\<project digest>` directory. Backups may include original configuration secrets. Protect this directory and do not share it. File publication is atomic per file. A process crash during multiple replacements can require manual recovery from the backup. Disable concurrent edits during installation.

## Codex Cloud and offline use

Cloud remains unverified. A remote task needs its own approved environment setup, an OS-matched binary and dependency verification, separate trust and a new host smoke test. Do not run this Windows installer there. A desktop plugin cannot install a runtime in a remote environment. Treat remote storage as temporary until persistence, isolation and retention are confirmed. Leave memory disabled. Never copy a personal database or forward the PC's server. Any future transfer requires explicit, supported export and import.

Planning, local simulation, recall and context work offline once installed. A restricted host may deny execution or discovery. Report the limitation and stop. No automatic fallback to another provider, model or network service is supplied.

See the official [plugin packaging](https://developers.openai.com/plugins/build/plugins), [skills](https://developers.openai.com/codex/skills/), [MCP](https://developers.openai.com/codex/mcp/), [App Server](https://developers.openai.com/codex/app-server/) and [Cloud environment](https://developers.openai.com/codex/cloud/environments/) guides.

Adapted from NEE `f1b786ca` under Apache-2.0, including `integrations/skills/nisaba`, `compat/python/hosts.py`, `install.py` and `docs/nee/hosts.md`.
