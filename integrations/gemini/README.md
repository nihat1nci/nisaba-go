# Nisaba for Gemini CLI · Windows x64 private beta

From the verified full ZIP root, run `.\Install-Nisaba.ps1 -Client gemini -Workspace 'D:\Work\Example'`. Review the preview and enter `YES` only for a trusted project. Approve the server separately in the client. The following manual steps are for individual adapter operations. See the full kit's `README.txt` for upgrades and rollback.

Use a trusted, extracted v2.0.0-rc.2 package outside the project. Verify its checksum against a trusted release record before running scripts. The local test certificate is not publicly trusted. Keep system trust and security controls intact. 64-bit Windows PowerShell 5.1 or PowerShell 7.4+ and an eligible Gemini CLI install are required. The package supplies the interpreter and Rust module. No system Python, Node installation for Nisaba itself, account reader or background service is needed.

## Connect one project

Start in the extracted directory. Inspect each preview. Run the corresponding Apply command only if you approve.

```powershell
.\integrations\Install-Runtime.ps1
.\integrations\Install-Runtime.ps1 -Action Apply
$project = 'D:\Work\Example'
$setup = '.\integrations\gemini\Install-Nisaba.ps1'
& $setup -Workspace $project
& $setup -Workspace $project -Action Apply
```

The installer preserves existing settings and adds one stdio entry in `.gemini/settings.json` and one skill in `.gemini/skills/nisaba-maestro/SKILL.md`. Only use a project you trust. Check absolute machine paths before sharing changes. No trust decision, automatic tool permission or provider credential is installed. Configure workspace trust in Gemini CLI yourself. From the project directory inspect `gemini skills list --all` and `gemini mcp list`. If the folder is untrusted or the server is disconnected, stop. Review the project before granting any permissions.

Choose the same flags on preview and apply. The default exposes readiness, review, evaluation, planning, simulation and context. `-Repository` adds bounded local file ranking and session cache reuse without Git execution. `-Memory` permits reads of approved local notes in the gemini-local namespace. Alternatively `-SharedMemory` explicitly selects codex-local in this project for use with Codex or opted-in Claude Code. Never enable both. Notes and backups are unencrypted.

### Optional native extension

The extension contains the skill only. Its portable manifest does not expose a server across projects. Use `-Extension` on both project setup commands to manage only this project's server. Use a single skill layout. Remove the old layout before switching. Gemini CLI installs extensions for the user, enabled by default. This is a separate decision. Review the exact package first. Run installation from the reviewed extension folder. Gemini CLI 0.74.1 can record trust for the current directory during installation. Return to the project before checking workspace status. Review each command individually.

```powershell
$source = 'D:\Tools\Nisaba\integrations\gemini\nisaba-v2'
gemini extensions validate $source
Push-Location -LiteralPath $source
try { gemini extensions install $source } finally { Pop-Location }
gemini extensions list
gemini skills list --all
gemini extensions disable nisaba-v2 --scope workspace
gemini extensions enable nisaba-v2 --scope workspace
```

Only approve a source you have inspected. Disabling the skill does not remove the separate MCP entry. On 0.74.1 the standalone MCP disable command did not find this project entry. Use the project uninstall action to disconnect it. To update the native extension, uninstall it before installing the verified new directory. No Gemini hooks or subagents are required. Respect client policy, tool approvals and the user's budget.

## Inspect or resume

Ask for a Nisaba Maestro review. Use the project's selected MCP server. Plans are local. The offline simulator cannot prove that a live agent ran tests. For approved local operations use this installed command from PowerShell. An example of a read-only readiness check follows.

```powershell
$base = "$env:LOCALAPPDATA\Programs\Nisaba\v2.0.0-rc.2"
$entry = @('-I','-S','-B','-X','utf8',"$base\nisaba.py")
& "$base\nisaba-hermes\python.exe" @entry doctor --workspace $project
```

Use that same command prefix for the [memory proposal](../../docs/memory.md) and [Maestro resume](../../docs/maestro.md) examples. Proposals require separate human approval of the identical request. Do not replay cancelled writes. Keep authentication in the client. If a capability is missing, report its name, unsupported status and available local fallback.

## Upgrade and remove

Use `PreviewUpgrade` followed by `Upgrade` to reapply a verified skill, change optional flags or move the project to the package's runtime. Include the desired full set of switches. Unchanged upgrades return present. Existing settings must be strict JSON. Collisions, edited files, invalid backups or ambiguous keys stop the operation.

```powershell
& $setup -Workspace $project -Action PreviewUpgrade -Repository
& $setup -Workspace $project -Action Upgrade -Repository
& $setup -Workspace $project -Action PreviewUninstall
& $setup -Workspace $project -Action Uninstall
```

Uninstall restores the exact original bytes. Keep backups under `%LOCALAPPDATA%\Nisaba\gemini-projects` private. Other hosts, saved notes and runtime versions stay in place. For the optional extension, run `gemini extensions uninstall nisaba-v2` only if no other workspace needs it.

## Limits

Test target is Gemini CLI 0.74.1. The real CLI checks local extension, skill and server discovery. Independent stdio sessions test actual tool calls, cancellation and memory recovery. Live provider turns, account eligibility, billing, delegated agents, Gemini web, the API and Antigravity are outside these checks. See Google's [access notice](https://geminicli.com/), [extensions](https://geminicli.com/docs/extensions/), [reference](https://geminicli.com/docs/extensions/reference/), [workspace trust](https://geminicli.com/docs/cli/trusted-folders/), [skills](https://geminicli.com/docs/cli/skills/), [MCP](https://geminicli.com/docs/tools/mcp-server/), [hooks](https://geminicli.com/docs/hooks/) and [subagents](https://geminicli.com/docs/core/subagents/).
