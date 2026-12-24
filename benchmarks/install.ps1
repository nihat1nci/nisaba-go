#requires -Version 5.1
# Offline local matrix. Use a fresh process per host. Adapted from M10 clean_install,
# NEE f1b786ca tests/test_installed.py and installer/windows/test_guard.ps1 (Apache-2.0).
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][ValidatePattern('^[a-fA-F0-9]{64}$')][string]$Sha256,
    [Parameter(Mandatory)][string]$Output,
    [Parameter(Mandatory)][ValidateSet('codex','claude','gemini')][string]$Client
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
if ((Get-FileHash -LiteralPath $Archive).Hash -ne $Sha256) {throw 'Unverified archive.'}
if ($Output -notmatch '^[A-Za-z]:\\' -or (Test-Path -LiteralPath $Output)) {throw 'Use a new local directory.'}
$identity=[Security.Principal.WindowsIdentity]::GetCurrent()
if ([Security.Principal.WindowsPrincipal]::new($identity).IsInRole('Administrators')) {throw 'Use a normal user.'}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$pkg=Join-Path $Output 'kit'
[IO.Compression.ZipFile]::ExtractToDirectory($Archive,$pkg)
$project=Join-Path $Output ('Work '+[char]0x00d6+[char]0x015f)
[void][IO.Directory]::CreateDirectory($project)
$env:LOCALAPPDATA=Join-Path $Output 'local'
$env:USERPROFILE=Join-Path $Output 'home'
$env:APPDATA=Join-Path $Output 'roaming'
$env:Path="$env:SystemRoot\System32;$env:SystemRoot\System32\WindowsPowerShell\v1.0"
foreach ($tool in 'python','rustc','cargo','git','cl','node','pwsh') {
    if (Get-Command "$tool.exe" -CommandType Application -ErrorAction SilentlyContinue) {throw "Unexpected tool $tool"}
}
$setup=Join-Path $pkg 'Install-Nisaba.ps1'
$options=@{Workspace=$project;Client=$Client;Approve=$true}
$cfg=Join-Path $project (@{codex='.codex\config.toml';claude='.mcp.json';gemini='.gemini\settings.json'}[$Client])
[void][IO.Directory]::CreateDirectory((Split-Path $cfg))
$original=if ($Client -eq 'codex') {'# local settings'}else{'{"value":123456789.123456,"mcpServers":{"existing":{"command":"other"}}}'}
[IO.File]::WriteAllText($cfg,$original)
$originalHash=(Get-FileHash -LiteralPath $cfg).Hash
$proof=[ordered]@{sha256=$Sha256; client=$Client; shell=$PSVersionTable.PSVersion.ToString(); developer_tools=$false}
function Invoke-Lifecycle([string]$Name,[switch]$Extra) {
    [IO.File]::AppendAllText("$Output\events.txt",([DateTime]::UtcNow.ToString('o')+" $Name"+[Environment]::NewLine))
    & $setup @options -Action $Name -Memory:$Extra -Repository:$Extra | ConvertFrom-Json
}
function Assert-Blocked([scriptblock]$Test,[string]$Reason) {
    try {& $Test | Out-Null} catch {
        if ($_.Exception.Message -notmatch $Reason) {throw}
        return
    }
    throw "Expected refusal: $Reason"
}
$preview=Invoke-Lifecycle Preview
if ($preview.runtime.reuse -or !$preview.verified -or (Test-Path $env:LOCALAPPDATA) -or
    $preview.project.change.addServer -ne 'nisaba_v2' -or (Get-FileHash $cfg).Hash -ne $originalHash) {throw 'Preview wrote files.'}
$clock=[Diagnostics.Stopwatch]::StartNew()
$result=Invoke-Lifecycle Install
$proof.install_ms=$clock.ElapsedMilliseconds
$proof.first_ms=$result.runtime.start_ms
$proof.project_ms=$result.project.start_ms
$runtime=Split-Path $result.runtime.runtime
if ($result.project.status -ne 'installed' -or $result.runtime.reuse -or $proof.first_ms -ge 2000) {throw 'Cold launch failed.'}
[IO.File]::WriteAllText("$Output\cold.json",($proof|ConvertTo-Json))
$proof.runtime_bytes=(Get-ChildItem -LiteralPath $runtime -Force -File -Recurse | Measure-Object -Property Length -Sum).Sum
$baseline=(Get-FileHash $cfg).Hash
if ($baseline -eq $originalHash -or (Invoke-Lifecycle Install).project.status -ne 'present') {throw 'Repeat failed.'}
$doctor=Invoke-Lifecycle Doctor
if ($doctor.status -ne 'ready') {throw 'Doctor failed.'}
$proof.doctor_ms=$doctor.start_ms
Assert-Blocked {& $setup -RetireRuntime -Approve} 'Uninstall all'
$lock=[IO.File]::Open($cfg,'Open','Read','None')
try {Assert-Blocked {Invoke-Lifecycle Upgrade -Extra} 'ReadAllBytes|IOException|process|used|kullan'} finally {$lock.Dispose()}
if ((Get-FileHash $cfg).Hash -ne $baseline) {throw 'Locked configuration changed.'}
$upgrade=Invoke-Lifecycle Upgrade -Extra
if (!$upgrade.runtime.reuse -or $upgrade.project.status -ne 'upgraded' -or
    (Get-FileHash $cfg).Hash -eq $baseline -or (Invoke-Lifecycle Upgrade -Extra).project.status -ne 'present') {throw 'Upgrade failed.'}
$proof.upgrade_ms=$upgrade.project.start_ms
$managed=[IO.File]::ReadAllBytes($cfg)
[IO.File]::AppendAllText($cfg,' ')
Assert-Blocked {Invoke-Lifecycle Rollback} 'Managed file changed'
Assert-Blocked {Invoke-Lifecycle Uninstall} 'Managed file changed'
[IO.File]::WriteAllBytes($cfg,$managed)
if ((Invoke-Lifecycle Rollback).project.status -ne 'rolled_back' -or (Get-FileHash $cfg).Hash -ne $baseline -or
    (Invoke-Lifecycle Doctor).status -ne 'ready') {throw 'Rollback failed.'}
if ((Invoke-Lifecycle Uninstall).project.status -ne 'removed' -or (Get-FileHash $cfg).Hash -ne $originalHash -or
    (Invoke-Lifecycle Uninstall).project.status -ne 'absent') {throw 'Uninstall failed.'}
if (@(Get-ChildItem $project -Recurse -File -Force).Count -ne 1) {throw 'Unexpected project files.'}
$retired=& $setup -RetireRuntime -Approve | ConvertFrom-Json
if ($retired.status -ne 'archived' -or (Test-Path $runtime) -or !(Test-Path "$($retired.backup)\nisaba.py")) {throw 'Retire failed.'}
$proof.checks=@('preview','install','idempotent','doctor','active-guard','locked','upgrade','edits','rollback','uninstall','retire')
$proof.passed=$true
[IO.File]::WriteAllText("$Output\install.json",($proof|ConvertTo-Json))
$proof|ConvertTo-Json -Compress
