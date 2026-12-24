<p align="center">
  <img src="docs/nisaba-gold.png" width="118" height="118" alt="Nisaba">
</p>

<h1 align="center">Nisaba — Universal Agent Maestro</h1>

<p align="center"><strong>Plan a code review. Keep the evidence. Pick it up tomorrow.</strong></p>
<p align="center">Codex CLI &nbsp; · &nbsp; Claude Code &nbsp; · &nbsp; Gemini CLI</p>
<p align="center"><kbd>Windows x64</kbd> &nbsp; <kbd>Rust</kbd> &nbsp; <kbd>Local MCP</kbd> &nbsp; <kbd>v2.0.0-rc.2</kbd></p>

<p align="center">
  <a href="#quick-start">Quick start</a> &nbsp;·&nbsp;
  <a href="#try-a-review">Live example</a> &nbsp;·&nbsp;
  <a href="#what-the-numbers-mean">Benchmarks</a> &nbsp;·&nbsp;
  <a href="SECURITY.md">Privacy</a> &nbsp;·&nbsp;
  <a href="README.tr.md">Türkçe</a>
</p>

A refund bug touches one function, two tests and 1,900 lines of logs. Which files should your agent inspect first? Who checks the permissions change? What evidence does the next session need?

**Nisaba brings the same review workflow to three coding clients.** Maestro turns a request into a plan with named responsibilities, dependencies and approval points. You can try it locally before spending a model call. The client stays in charge of tool access, delegation and billing.

```text
                      ┌─ Executor ───────────┐
Request ── Planner ──┤                      ├── Verifier ── Reviewer
                      └─ Security reviewer ──┘
```

The verifier depends on both reviews. The default simulator runs the five roles sequentially. Each role is a step in a plan. No paid agent starts automatically.

| What you need | What Nisaba gives you |
| --- | --- |
| A review you can explain | [Maestro](docs/maestro.md) shows the steps, dependencies, budgets and the reason a step stopped. Save a checkpoint to resume a simulation. |
| A starting point in a large project | [Repository search](docs/repo.md) ranks declarations, identifies likely tests and reuses checked results within a connection. |
| A smaller, traceable input | [Context selection](docs/context.md) keeps required snippets, folds repeated logs and records omitted paths, ranges and reasons. |
| Continuity between sessions | [Local memory](docs/memory.md) recalls approved notes and searches transcripts you explicitly supply. Choose whether clients share a project namespace. |
| A way to reuse a good decision | [Skill review](docs/learning.md) previews a proposed change, lets you approve the exact version and supports rollback. |

## Quick start

**[v2.0.0-rc.2 pre-release](https://github.com/nihat1nci/nisaba-go/releases/tag/v2.0.0-rc.2)** · [Download the Windows x64 ZIP](https://github.com/nihat1nci/nisaba-go/releases/download/v2.0.0-rc.2/Nisaba-v2.0.0-rc.2-windows-x64.zip) · [SHA-256 checksum](https://github.com/nihat1nci/nisaba-go/releases/download/v2.0.0-rc.2/Nisaba-v2.0.0-rc.2-windows-x64.zip.sha256)

Start with Windows 11 x64, 64-bit Windows PowerShell 5.1 or PowerShell 7.4+ and one supported CLI. The Windows kit includes its own Python interpreter and Rust module. Keep the client closed during setup.

### Connect from a trusted nisaba-go checkout

**No personal certificate or separate Python installation is needed.** Verify the checkout through a trusted channel first. Close your client, open PowerShell at the repository root and choose an existing project. Use `codex`, `claude` or `gemini`.

```powershell
$client = 'codex'
$project = 'D:\Work\Example'
.\Connect-Nisaba.ps1 -Client $client -Workspace $project -Memory -Repository
```

This installs the project skill and connects eight tools to the local Rust core. The two switches explicitly allow memory reads and repository scanning. Omit either to withhold that permission. Notes stay separate per client. Writes and [skill review grants](docs/learning.md) require separate approval.

The command checks the ZIP and installer hashes, then the installer verifies the signed file list. Review the paths and permissions before typing `YES`. Cancelling keeps the extracted kit and leaves the project unchanged. A successful local check shows `Connection` as `ready`. Reopen the client and review project trust and MCP permissions there. If Windows policy blocks a script, stop. Never import a certificate or weaken policy to get past a warning.

**Using both Codex and Gemini in one project?** Gemini can also discover the Codex project skill. For a fresh setup, add `-Plugin` to the Codex command above and install the [native Codex plugin](integrations/codex/README.md#native-plugin-option) from the verified kit as shown below. This keeps one Nisaba skill visible in Gemini. The other two clients use the ordinary command with their own client name. The `-Plugin` switch alone configures only MCP.

```powershell
$kit = "$env:LOCALAPPDATA\NisabaKits\v2.0.0-rc.2"
codex plugin marketplace add "$kit\integrations\codex"
codex plugin add nisaba-v2@nisaba-local
```

If you already use a project skill, review removal and reinstall before switching layouts. Do not edit managed settings. The steps below are an alternative for recipients of the ZIP alone.

### 1. Verify and extract the kit

From a **nisaba-go** checkout, follow the [verified Windows extraction steps](windows/README.md) or open the `windows` directory. If you already have the signed kit, use the folder containing its ZIP. A GitHub source download may contain the kit as a second ZIP. Run the installer from the extracted **kit** root.

```powershell
Get-FileHash .\Nisaba-v2.0.0-rc.2-windows-x64.zip -Algorithm SHA256
```

Match the hash against a trusted release digest obtained separately. Stop on a mismatch. Extract to a new, empty local folder outside your project. Keep that folder for future checks and removal. The local signing certificate has no public trust chain or timestamp. Respect machine policy. Never disable security controls to install.

### 2. Connect one project

Open PowerShell in the extracted kit. Replace the path with an existing project you trust. Choose `codex`, `claude` or `gemini`.

```powershell
$project = 'D:\Work\Example'
$client = 'codex'
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Preview
.\Install-Nisaba.ps1 -Client $client -Workspace $project
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Doctor
```

Read the preview. Enter `YES` to accept the project changes. Reopen your client and review its trust and server permissions separately. Doctor checks local registration and the runtime. Your provider account stays with your client.

### 3. Ask for a plan

> Use Nisaba to plan a review of the refund handler. Show every role and approval point. Stop before making changes.

This is a suggested prompt for your client. A real chat may cost money. To see exactly what Nisaba produces locally, run the example below.

## Try a review

From your project in PowerShell, run this example with the installed kit. The path is a label. The simulation uses built-in results, leaves your files unchanged and makes zero model calls.

```powershell
$base = "$env:LOCALAPPDATA\Programs\Nisaba\v2.0.0-rc.2"
$entry = @('-I','-S','-B','-X','utf8',"$base\nisaba.py")
$task = '{"id":"review-17","revision":"r1","intent":"review","paths":["src/main.rs"]}'
$plan = $task | & "$base\nisaba-hermes\python.exe" @entry plan | ConvertFrom-Json
$run  = $task | & "$base\nisaba-hermes\python.exe" @entry simulate | ConvertFrom-Json
$plan.steps.role -join ' -> '
$run | Select-Object state, simulated, persisted
$run.snapshot.usage | Select-Object steps, agent_calls
```

**Expected result**

```text
planner -> executor -> security_reviewer -> verifier -> reviewer

state       simulated  persisted
completed   True       False

steps       agent_calls
5           0
```

Want to interrupt the run and come back to it? The [checkpoint walkthrough](docs/maestro.md#try-it) pauses after the first wave, resumes the job and demonstrates duplicate delivery.

## Client support

| Tested client | Setup choices | Verified in the client |
| --- | --- | --- |
| [Codex CLI](integrations/codex/README.md) 0.180.0-alpha.5 | Project skill or native plugin | Discovery and eight tool calls through App Server in both modes |
| [Claude Code](integrations/claude/README.md) 2.1.358 | Project skill or plugin | Plugin inventory and pending, rejected and connected MCP states |
| [Gemini CLI](integrations/gemini/README.md) 0.74.1 | Project skill or optional extension | Discovery, workspace trust and MCP connection with Node 24.24.0 |

For Claude and Gemini the eight tool calls ran through a separate local stdio client using the generated configuration. Optional plugins and extensions require their own host installation. The checks used isolated profiles on one Windows machine. In a live model test, Codex called `nisaba_plan` and returned the same job ID, binding and five roles as the local core. Live Claude and Gemini conversations, cloud sessions, Linux and macOS remain unverified.

<details>
<summary><strong>Which tools can my client see?</strong></summary>

| Tool | Purpose | Access |
| --- | --- | --- |
| `nisaba_plan` | Build a dependency graph | Default |
| `nisaba_simulate` | Exercise a plan offline | Default |
| `nisaba_doctor` | Inspect runtime capabilities | Default |
| `nisaba_review` | Rank supplied Python snippets | Default |
| `nisaba_evaluate` | Check the ranker on six built-in fixtures | Default |
| `nisaba_context` | Select evidence from supplied inputs | Enabled by the project installer |
| `nisaba_repo` | Rank workspace files and declarations | Opt in with `-Repository` |
| `nisaba_memory` | Read saved notes or search sessions | Opt in with `-Memory` |

An additional `nisaba_skill_review` tool requires a separately granted skill. The [stdio contract](docs/rust-core.md) and [skill guide](docs/learning.md) explain those controls.

</details>

## What the numbers mean

**What happens when the important file is the longest one?** In this test the selector kept all 12,231 tokens. Most of the savings came from unrelated code and repetitive log output.

| Local input | Full | Selected |
| --- | ---: | ---: |
| Tiny task | 203 | 203 |
| Repeated log, 1,900 lines | 7,871 | 278 |
| Long optional file | 12,230 | 203 |
| Long required file | 12,231 | 12,231 |
| **All 16 cases combined** | **38,667** | **15,509** |

Four examples shown above. The total includes all 16 paired fixtures, counted locally with `o200k_base`. The reduction was **59.9% across this workload** and 17.0% across the five smaller legacy examples. Provider charges, model quality and end-to-end response times were outside this experiment. [Reproduce the comparison](docs/context.md#reproduce-the-paired-measurement).

## What stays on your machine

The Rust core handles planning, budgets, approvals, caching and the MCP connection. One host owns each local stdio session. The bundled interpreter loads the native module. Each explicit memory request starts a separate, verified worker with a fresh working directory. The memory layer reuses selected Hermes Agent stores and search routines. [Compatibility and differences](docs/release.md) are documented by component.

- Memory and repository scanning start disabled. Add only the flags you want. Claude and Gemini can explicitly share the Codex namespace with `-SharedMemory`.
- Notes and backups are local plaintext. Review any context before sending it to a model. Providers may require accounts, network access and usage fees.
- Nisaba runs without a central service, background daemon, desktop launcher or web UI. It does not train a model or sign in to another client's account.

## Manage an installation

Close the client. Open the extracted kit. If you used `Connect-Nisaba.ps1`, run `Set-Location "$env:LOCALAPPDATA\NisabaKits\v2.0.0-rc.2"` first. Use the same project and client variables from setup. Run **one** action at a time. Repeat any optional flags you want to keep on upgrade.

```powershell
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Upgrade
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Rollback
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Uninstall
```

Changes to managed files stop the operation. Rollback restores the previous runtime and its security limitations. Uninstall restores the original project settings. Shared binaries, backups and local data remain available. Keep machine-specific settings out of Git. See [Windows installation and retirement](integrations/README.windows.txt).

## Explore the project

[Build the Rust core](docs/rust-core.md#build-and-run) · [Release notes](CHANGELOG.md) · [Security and privacy](SECURITY.md) · [Component provenance](docs/release.md)

Nisaba source is licensed under [Apache 2.0](LICENSE). The Windows kit includes separate third-party notices and a CycloneDX inventory. The Nisaba logo and brand marks belong to the project owner. Reuse requires separate permission.
