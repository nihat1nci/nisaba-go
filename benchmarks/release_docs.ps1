#requires -Version 7.4
# Run in a fresh shell. Extends install.ps1 with interactive confirmations and CLI examples.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][ValidatePattern('^[a-fA-F0-9]{64}$')][string]$Sha256,
    [Parameter(Mandatory)][string]$Output
)
$ErrorActionPreference='Stop'
if ((Get-FileHash -LiteralPath $Archive).Hash -ne $Sha256) {throw 'Unverified archive.'}
if ($Output -notmatch '^[A-Za-z]:\\' -or (Test-Path -LiteralPath $Output)) {throw 'Use a new local directory.'}
$identity=[Security.Principal.WindowsIdentity]::GetCurrent()
if ([Security.Principal.WindowsPrincipal]::new($identity).IsInRole('Administrators')) {throw 'Use a normal user.'}
$kit=Join-Path $Output 'kit'
[IO.Compression.ZipFile]::ExtractToDirectory($Archive,$kit)
$ps51="$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$env:LOCALAPPDATA="$Output\local"
$project="$Output\Example Project"
[void][IO.Directory]::CreateDirectory($project)
$setup="$kit\Install-Nisaba.ps1"
$no=('NO'|& $ps51 -NoProfile -File $setup -Client codex -Workspace $project) -join [char]10
if($LASTEXITCODE -or $no -notmatch 'cancelled' -or $no -notmatch 'config.toml' -or (Test-Path $env:LOCALAPPDATA) -or (Get-ChildItem $project -Force)){throw 'decline'}
$yes=('YES'|& $ps51 -NoProfile -File $setup -Client codex -Workspace $project) -join [char]10
if($LASTEXITCODE -or $yes -notmatch 'installed' -or !(Test-Path "$project\.codex\config.toml")){throw 'confirm'}
$doctor=& $setup -Client codex -Workspace $project -Action Doctor | ConvertFrom-Json
if($doctor.status -ne 'ready'){throw 'doctor'}
$guide=Get-Content -LiteralPath "$kit\README.md" -Raw -Encoding utf8
$base = "$env:LOCALAPPDATA\Programs\Nisaba\v2.0.0-rc.2"
$entry = @('-I','-S','-B','-X','utf8',"$base\nisaba.py")
if(!$guide.Contains('Nisaba\v2.0.0-rc.2') -or !$guide.Contains(' -Action Doctor')){throw 'guide version'}
$task = '{"id":"review-17","revision":"r1","intent":"review","paths":["src/main.rs"]}'
if(!$guide.Contains($task)){throw 'README example changed'}
Push-Location -LiteralPath $project
try {
    $plan=$task | & "$base\nisaba-hermes\python.exe" @entry plan | ConvertFrom-Json
    $simulation=$task | & "$base\nisaba-hermes\python.exe" @entry simulate | ConvertFrom-Json
    if($plan.intent -ne 'review' -or !$plan.waves -or !$simulation.simulated -or
       $simulation.state -ne 'completed' -or $simulation.persisted){throw 'review'}
    $roles=$plan.steps.role -join ','
    if ($roles -cne 'planner,executor,security_reviewer,verifier,reviewer' -or
        $simulation.snapshot.usage.steps -ne 5 -or $simulation.snapshot.usage.agent_calls -ne 0) {
        throw 'README role or simulation result changed'
    }
    $context=Get-Content -LiteralPath "$kit\docs\context.md" | Where-Object { $_.StartsWith('{"mode":"select"') }
    if(@($context).Count -ne 1){throw 'context example'}
    $result=$context | & "$base\nisaba-hermes\python.exe" @entry context | ConvertFrom-Json
    if(!$result.context -or !$result.sources){throw 'context'}
    '{"op":"scan","query":"refund ledger policy","limit":5}' | & "$base\nisaba-hermes\python.exe" @entry repo | Out-Null
    if($LASTEXITCODE){throw 'scan'}
    '{"op":"read"}' | & "$base\nisaba-hermes\python.exe" @entry memory --memory-host codex | Out-Null
    if($LASTEXITCODE){throw 'memory'}
    '{"op":"list"}' | & "$base\nisaba-hermes\python.exe" @entry skills --memory-host local | Out-Null
    if($LASTEXITCODE){throw 'skills'}
} finally {
    Pop-Location
}
$remove=('YES'|& $ps51 -NoProfile -File $setup -Client codex -Workspace $project -Action Uninstall) -join [char]10
if($LASTEXITCODE -or $remove -notmatch 'removed' -or (Test-Path "$project\.codex\config.toml")){throw 'remove'}
$s=[ordered]@{sha256=$Sha256;review_roles=$roles;agent_calls=$simulation.snapshot.usage.agent_calls;decline_no_changes=$true;confirm_install=$true;confirm_remove=$true
    checks=@('doctor','plan','simulate','context','repo','memory','skills')}
[IO.File]::WriteAllText("$Output\docs.json",($s|ConvertTo-Json),[Text.UTF8Encoding]::new($false))
$s|ConvertTo-Json -Compress
