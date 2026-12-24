# Windows x64 · v2.0.0-rc.2

[Release notes](https://github.com/nihat1nci/nisaba-go/releases/tag/v2.0.0-rc.2) · [Windows x64 ZIP](https://github.com/nihat1nci/nisaba-go/releases/download/v2.0.0-rc.2/Nisaba-v2.0.0-rc.2-windows-x64.zip) · [SHA-256 checksum](https://github.com/nihat1nci/nisaba-go/releases/download/v2.0.0-rc.2/Nisaba-v2.0.0-rc.2-windows-x64.zip.sha256)

The [Windows kit](Nisaba-v2.0.0-rc.2-windows-x64.zip) includes the runtime, three project adapters, installation and removal commands, licenses and the software bill of materials. The files at the top of the repository are for building Nisaba. Run the installer from the **extracted Windows kit**.

## Connect from a trusted Git checkout

Close the client and run this command in the **repository root** with your project path. It verifies and extracts the bundled ZIP, asks for approval and checks the connection. No personal certificate is required. These flags allow memory reads and repository scanning. See the [multi-client instructions](../README.md#connect-from-a-trusted-nisaba-go-checkout) before using Codex and Gemini together.

```powershell
.\Connect-Nisaba.ps1 -Client codex -Workspace 'D:\Work\Example' -Memory -Repository
```

## Verify the download manually

The expected SHA-256 for this pre-release is `ae45c368d162482f51ef26ac6c4f8eb08b7c0aa1c969e5caa445959d92ee0913`. Confirm this value through a trusted release channel. The kit uses a locally signed file inventory. Windows may not trust the publisher. A checksum from a compromised copy of the repository cannot authenticate that same copy.

Open PowerShell at the root of the Git checkout. The commands below verify the kit, extract it to a fresh directory inside your local profile and switch to the extracted kit.

```powershell
$zip = '.\windows\Nisaba-v2.0.0-rc.2-windows-x64.zip'
$expected = 'ae45c368d162482f51ef26ac6c4f8eb08b7c0aa1c969e5caa445959d92ee0913'
if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $expected) { throw 'Checksum mismatch' }
$kit = Join-Path $env:LOCALAPPDATA 'NisabaKits\v2.0.0-rc.2'
if (Test-Path -LiteralPath $kit) { throw 'Choose a fresh kit directory' }
Expand-Archive -LiteralPath $zip -DestinationPath $kit -ErrorAction Stop
Set-Location -LiteralPath $kit
```

## Connect a project

Close your client. Choose an existing trusted project outside this repository. Set the client to `codex`, `claude` or `gemini`.

```powershell
$project = 'D:\Work\Example'
$client = 'codex'
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Preview
.\Install-Nisaba.ps1 -Client $client -Workspace $project
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Doctor
```

Review the paths before confirming with `YES`. Open your client and review its trust and MCP permissions. Keep this extracted kit for checks and removal. No trust store or execution policy change is required. If a policy prevents execution, stop.

[Full setup and removal](../README.md#manage-an-installation) · [Türkçe kurulum](../README.tr.md#kurulum) · [Privacy and local signer](../SECURITY.md)
