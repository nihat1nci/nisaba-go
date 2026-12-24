#requires -Version 5.1
# Per-user, versioned deployment. Preserve every existing installation.
[CmdletBinding()]
param([ValidateSet('Preview','Apply','PreviewRetire','Retire')][string]$Action='Preview')
$client='runtime'
[switch]$Memory=$true
[switch]$Repository=$true
. "$PSScriptRoot\Runtime.ps1"
$source=Split-Path $PSScriptRoot
$root=Join-Path $env:LOCALAPPDATA 'Programs\Nisaba\v2.0.0-rc.2'
$runtime=Join-Path $root 'nisaba.py'
Assert-NisabaPath $root
Test-NisabaCore (Join-Path $source 'nisaba.py')
$exists=Test-Path -LiteralPath $root
if ($exists) {Test-NisabaCore $runtime}
$info=[ordered]@{status='preview';runtime=$runtime;reuse=$exists;sha256=$beta}
$support=@('nisaba.py','nisaba_native.pyd','LICENSES.txt','LICENSE','memory\runtime.sha256','memory\LICENSE.hermes','memory\upstream.json')
if ($Action -in 'PreviewRetire','Retire') {
    if (!$exists) {return '{"status":"absent"}'}
    # Conservatively keep rollback targets while ANY project receipt is active.
    foreach ($hostName in 'codex','claude','gemini') {
        $stores=Join-Path $env:LOCALAPPDATA "Nisaba\$hostName-projects"
        Assert-NisabaPath $stores
        if (![IO.Directory]::Exists($stores)) {continue}
        foreach ($folder in Get-ChildItem -LiteralPath $stores -Directory -Force) {
            $active=Join-Path $folder.FullName 'active.json'
            Assert-NisabaPath $active
            if (Test-Path -LiteralPath $active) {throw 'Uninstall all managed projects before retirement.'}
        }
    }
    $inventory=@($support)+@(Get-Content -LiteralPath "$root\memory\runtime.sha256" | ForEach-Object {
        'nisaba-hermes\'+($_ -split '  ',2)[1]
    })
    foreach ($folder in $root,"$root\memory","$root\nisaba-hermes") {
        Assert-NisabaPath $folder
        foreach ($item in Get-ChildItem -LiteralPath $folder -Force) {
            $name=$item.FullName.Substring($root.Length+1)
            if ($item.LinkType -or ($item.PSIsContainer -and $name -notin 'memory','nisaba-hermes') -or
                (!$item.PSIsContainer -and $name -notin $inventory)) {throw 'Unknown runtime content.'}
        }
    }
    foreach ($name in $support) {
        if ((Get-FileHash -LiteralPath "$root\$name").Hash -ne (Get-FileHash -LiteralPath "$source\$name").Hash) {
            throw 'Changed support file.'
        }
    }
    $info.change='Move unused runtime to a sibling backup directory. Keep local notes and project backups.'
    if ($Action -eq 'Retire') {
        $info.backup=$root+'.previous-'+[guid]::NewGuid().ToString('N')
        [IO.Directory]::Move($root,$info.backup)
        $info.status='archived'
    }
}
if ($Action -eq 'Apply') {
    if (!$exists) {
        $stage=$root+'.'+[guid]::NewGuid().ToString('N')+'.staging'
        Assert-NisabaPath $stage
        [void][IO.Directory]::CreateDirectory($stage)
        foreach ($name in $support) {
            $file=Join-Path $source $name
            Assert-NisabaPath $file
            $target=Join-Path $stage $name
            [void][IO.Directory]::CreateDirectory((Split-Path $target))
            [IO.File]::Copy($file,$target,$false)
        }
        $helpers=Join-Path $stage 'nisaba-hermes'
        [void][IO.Directory]::CreateDirectory($helpers)
        $manifest=Join-Path $stage 'memory\runtime.sha256'
        if ((Get-FileHash $manifest).Hash -ne (Get-FileHash (Join-Path $source 'memory\runtime.sha256')).Hash) {
            throw 'Runtime manifest changed.'
        }
        foreach ($row in [IO.File]::ReadAllLines($manifest)) {
            $digest,$name=$row -split '  '
            if ([IO.Path]::GetFileName($name) -cne $name -or $name.Contains(':')) {throw 'Invalid runtime filename.'}
            [IO.File]::Copy((Join-Path "$source\nisaba-hermes" $name),(Join-Path $helpers $name),$false)
        }
        Test-NisabaCore (Join-Path $stage 'nisaba.py')
        [IO.Directory]::Move($stage,$root)
    }
    Test-NisabaCore $runtime
    # Time the very first launch at the final path. No warm-up before the gate.
    $info.start_ms=Measure-NisabaCore $runtime @('mcp','--stdio','--workspace',$root,'--context','--memory-host','startup','--repo')
    $info.status='ready'
}
$info|ConvertTo-Json -Compress
