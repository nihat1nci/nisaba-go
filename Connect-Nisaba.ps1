#requires -Version 5.1
# Start from a trusted source checkout. The signed kit remains unchanged.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('codex','claude','gemini')][string]$Client,
    [Parameter(Mandatory)][string]$Workspace,
    [switch]$Memory,
    [switch]$Repository,
    [switch]$Plugin,
    [string]$Archive = "$PSScriptRoot\windows\Nisaba-v2.0.0-rc.2-windows-x64.zip"
)
. "$PSScriptRoot\integrations\Runtime.ps1"
$zipDigest = 'ae45c368d162482f51ef26ac6c4f8eb08b7c0aa1c969e5caa445959d92ee0913'
$entryDigest = 'b029e05042762d3fdb143393a14cd2e17c768a9dc65185e89961fcef9cee5aa5'
$kit = Join-Path $env:LOCALAPPDATA 'NisabaKits\v2.0.0-rc.2'
Assert-NisabaPath $Workspace
Assert-NisabaPath $kit
Assert-NisabaPath $Archive
if (![IO.Directory]::Exists($Workspace) -or
    $kit.StartsWith($Workspace.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase) -or
    ($Workspace.TrimEnd('\')+'\').StartsWith($kit+'\',[StringComparison]::OrdinalIgnoreCase)) {
    throw 'Choose an existing project outside the kit.'
}

# Hold the archive open against writers from verification through extraction.
$stream = [IO.File]::OpenRead($Archive)
try {
    if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $zipDigest) {
        throw 'Unexpected RC2 ZIP. Stop and verify the source.'
    }
    if (!(Test-Path -LiteralPath $kit)) {
        Expand-Archive -LiteralPath $Archive -DestinationPath $kit -ErrorAction Stop
    }
} finally { $stream.Dispose() }

# Authenticate the entry point even on reuse. It verifies the signed inventory
# before loading the adapters and checks it again after interactive approval.
$setup = Join-Path $kit 'Install-Nisaba.ps1'
if ((Get-NisabaDigest (Read-NisabaFile $setup)) -ne $entryDigest) {
    throw 'Unexpected cached installer. Check the extracted kit.'
}
$options = @{Client=$Client; Workspace=$Workspace; Memory=$Memory; Repository=$Repository; Plugin=$Plugin}
Write-Host "Verified RC2 archive. Kit directory: $kit"
$result = & $setup @options | ConvertFrom-Json
if ($result.PSObject.Properties['status'] -and $result.status -eq 'cancelled') {
    return 'Installation cancelled. The verified kit is retained.'
}
if ($result.project.status -notin 'installed','present') { throw 'Project setup failed.' }
$doctor = & $setup @options -Action Doctor | ConvertFrom-Json
if ($doctor.status -ne 'ready') { throw 'The local connection check failed.' }
[pscustomobject]@{
    Client=$Client
    Project=$result.project.status
    Memory=$Memory.IsPresent
    Repository=$Repository.IsPresent
    Connection=$doctor.status
    StartupMs=$doctor.start_ms
}