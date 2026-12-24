#requires -Version 7.4
# NEE f1b786ca tools/check_artifact_guards.py, installer/windows/test_guard.ps1 (Apache-2.0).
# Run only from a fresh developer process with two trusted release digests.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][string]$Digest,
    [Parameter(Mandatory)][string]$Previous,
    [Parameter(Mandatory)][string]$PreviousDigest,
    [Parameter(Mandatory)][string]$Output
)
$ErrorActionPreference='Stop'
if ((Get-FileHash $Archive).Hash -ne $Digest -or (Get-FileHash $Previous).Hash -ne $PreviousDigest -or
    (Test-Path -LiteralPath $Output)) {throw 'Expected trusted archives and fresh output.'}
$kit=Join-Path $Output 'kit'
$old=Join-Path $Output 'previous'
$project=Join-Path $Output 'work'
$env:LOCALAPPDATA=Join-Path $Output 'local'
[IO.Compression.ZipFile]::ExtractToDirectory($Archive,$kit)
[IO.Compression.ZipFile]::ExtractToDirectory($Previous,$old)
[void][IO.Directory]::CreateDirectory($project)
$setup=Join-Path $kit 'Install-Nisaba.ps1'
$evidence=[ordered]@{sha256=$Digest;previous=$PreviousDigest;refused=@();upgrades=@()}
function Assert-Refused([string]$Case,[scriptblock]$Attempt) {
    try {& $Attempt | Out-Null} catch {
        $evidence.refused+=$Case
        return
    }
    throw "Expected failure: $Case"
}
function Invoke-Check {& $setup -Client claude -Workspace $project -Action Preview | ConvertFrom-Json}
if (!(Invoke-Check).verified) {throw 'Missing provenance.'}
foreach ($name in 'SHA256SUMS.txt.p7s','SHA256SUMS.txt','integrations\Runtime.ps1','nisaba_native.pyd','nisaba-hermes\python314.zip') {
    $path=Join-Path $kit $name
    $bytes=[IO.File]::ReadAllBytes($path)
    $copy=$bytes.Clone()
    $copy[-1]=$copy[-1] -bxor 1
    try {
        [IO.File]::WriteAllBytes($path,$copy)
        Assert-Refused $name {Invoke-Check}
    } finally {[IO.File]::WriteAllBytes($path,$bytes)}
}
$extra=Join-Path $kit 'unexpected.txt'
[IO.File]::WriteAllText($extra,'negative test')
Assert-Refused 'extra' {Invoke-Check}
[IO.File]::Move($extra,(Join-Path $Output 'unexpected.txt'))
$link=Join-Path $Output 'linked.txt'
[void](New-Item -ItemType HardLink -Path $link -Target "$kit\README.txt")
try {Assert-Refused 'hardlink' {Invoke-Check}} finally {[IO.File]::Delete($link)}
if (!(Invoke-Check).verified -or (Test-Path $env:LOCALAPPDATA)) {throw 'Verification modified profile.'}
$prior=& "$old\integrations\Install-Runtime.ps1" -Action Apply | ConvertFrom-Json
foreach ($name in 'claude','codex','gemini') {
    $adapter="$old\integrations\$name\Install-Nisaba.ps1"
    $initial=& $adapter -Workspace $project -Action Apply | ConvertFrom-Json
    $file=$initial.files[0]
    $before=(Get-FileHash -LiteralPath $file).Hash
    $args11=@{Client=$name;Workspace=$project;Approve=$true}
    $new=& $setup @args11 -Action Upgrade -Memory -Repository | ConvertFrom-Json
    if ($new.project.status -ne 'upgraded' -or $new.runtime.runtime -eq $prior.runtime -or
        (Get-FileHash $file).Hash -eq $before) {throw 'Version transition failed.'}
    $back=& $setup @args11 -Action Rollback | ConvertFrom-Json
    $health=& $setup @args11 -Action Doctor | ConvertFrom-Json
    if ($back.project.status -ne 'rolled_back' -or $health.runtime -ne $prior.runtime -or
        (Get-FileHash $file).Hash -ne $before) {throw 'Previous version not restored.'}
    $remove=& $setup @args11 -Action Uninstall | ConvertFrom-Json
    if ($remove.project.status -ne 'removed' -or (Test-Path $file)) {throw 'Original project not restored.'}
    $evidence.upgrades+=$name
}
[IO.File]::WriteAllText("$Output\guards.json",($evidence|ConvertTo-Json))
$evidence|ConvertTo-Json -Compress
