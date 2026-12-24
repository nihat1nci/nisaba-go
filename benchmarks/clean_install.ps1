#requires -Version 7.4
# Developer release gate. Run from a fresh pwsh process. The profile must not exist.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][ValidatePattern('^[a-fA-F0-9]{64}$')][string]$Sha256,
    [Parameter(Mandatory)][string]$Output,
    [Parameter(Mandatory)][string]$Python
)
$ErrorActionPreference='Stop'
if ((Get-FileHash -LiteralPath $Archive).Hash -ne $Sha256) {throw 'Unverified archive.'}
if (![IO.Path]::IsPathFullyQualified($Output) -or (Test-Path -LiteralPath $Output)) {throw 'Use a fresh output directory.'}
$folder=Join-Path $Output 'extracted'
Expand-Archive -LiteralPath $Archive -DestinationPath $folder
$installer=Join-Path $folder 'integrations\Install-Runtime.ps1'
$profileRoot=Join-Path $Output 'profile'
$old=$env:LOCALAPPDATA
try {
    $env:LOCALAPPDATA=$profileRoot
    $plan=& $installer |ConvertFrom-Json
    if ($plan.reuse -or (Test-Path -LiteralPath $profileRoot) -or
        !$plan.runtime.StartsWith($profileRoot+'\',[StringComparison]::OrdinalIgnoreCase)) {throw 'Invalid preview.'}
    $clock=[Diagnostics.Stopwatch]::StartNew()
    $proof=[ordered]@{sha256=$Sha256;runtime=$plan.sha256;fresh=$true;first_ms=$null;passed=$false}
    try {
        $result=& $installer -Action Apply|ConvertFrom-Json
        $proof.install_ms=$clock.ElapsedMilliseconds
        $proof.first_ms=$result.start_ms
        if ([IO.Path]::GetFileName($plan.runtime) -eq 'nisaba.py') {
            $module=Join-Path (Split-Path $plan.runtime) 'nisaba_native.pyd'
            $proof.module=(Get-FileHash -LiteralPath $module).Hash.ToLowerInvariant()
        }
        if ($result.status -ne 'ready' -or $result.reuse -or $result.start_ms -ge 2000) {throw 'Cold launch failed.'}
        $stamp=(Get-Item -LiteralPath $plan.runtime).LastWriteTimeUtc
        $again=& $installer -Action Apply|ConvertFrom-Json
        if (!$again.reuse -or $again.start_ms -ge 2000 -or
            (Get-Item -LiteralPath $plan.runtime).LastWriteTimeUtc -ne $stamp) {throw 'Unexpected reinstallation.'}
        $proof.repeat_ms=$again.start_ms
    } catch {
        $proof.failure=$_.Exception.Message
        $proof.failed_after_ms=$clock.ElapsedMilliseconds
    }
    if ((Get-FileHash -LiteralPath $plan.runtime).Hash -ne $plan.sha256) {throw 'Deployment integrity failed.'}
    # Keep the failure even when the next 100 starts pass. Record creation vs protocol time.
    & $Python -I -S -B -X utf8 "$PSScriptRoot\startup.py" $plan.runtime (Join-Path $Output 'timing.json')
    $proof.passed=($LASTEXITCODE -eq 0 -and !$proof.Contains('failure'))
    $proof|ConvertTo-Json|Set-Content -LiteralPath (Join-Path $Output 'install.json') -Encoding utf8NoBOM
    if (!$proof.passed) {throw 'Clean installation gate failed.'}
} finally {$env:LOCALAPPDATA=$old}
