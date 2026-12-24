#requires -Version 5.1
# Offline Windows x64 package. Verify the ZIP against a trusted hash BEFORE running.
# Inventory and path checks adapted from NEE f1b786ca (Apache-2.0).
[CmdletBinding(DefaultParameterSetName='Project')]
param(
    [Parameter(Mandatory,ParameterSetName='Project')][ValidateSet('codex','claude','gemini')][string]$Client,
    [Parameter(Mandatory,ParameterSetName='Project')][string]$Workspace,
    [Parameter(Mandatory,ParameterSetName='Retire')][switch]$RetireRuntime,
    [Parameter(ParameterSetName='Project')][ValidateSet('Preview','Install','Doctor','Upgrade','Rollback','Uninstall')][string]$Action='Install',
    [switch]$Memory, [switch]$SharedMemory, [switch]$Repository, [switch]$Plugin,
    [switch]$Approve
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or ![Environment]::Is64BitProcess -or
    [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString() -ne 'X64') {
    throw 'This package supports Windows x64 only.'
}
function Assert-LocalPackage([string]$Path) {
    if ($Path -notmatch '^[A-Za-z]:\\[^:]+$') {throw 'Use a local package directory.'}
    while ($Path.Length -gt 3) {
        if ([IO.File]::GetAttributes($Path) -band [IO.FileAttributes]::ReparsePoint) {throw 'Linked package refused.'}
        $Path=[IO.Path]::GetDirectoryName($Path)
    }
}
function Test-Release {
    Assert-LocalPackage $PSScriptRoot
    $list=Join-Path $PSScriptRoot 'SHA256SUMS.txt'
    $sig=$list+'.p7s'
    foreach ($file in $list,$sig) {
        $item=Get-Item -LiteralPath $file -Force
        if ($item.LinkType -or $item.Length -gt 65536) {throw 'Invalid release metadata.'}
    }
    if ($PSVersionTable.PSVersion.Major -eq 5) {Add-Type -AssemblyName System.Security}
    else {Add-Type -AssemblyName System.Security.Cryptography.Pkcs}
    $bytes=[IO.File]::ReadAllBytes($list)
    $content=[Security.Cryptography.Pkcs.ContentInfo]::new($bytes)
    $cms=[Security.Cryptography.Pkcs.SignedCms]::new($content,$true)
    $cms.Decode([IO.File]::ReadAllBytes($sig))
    $cms.CheckSignature($true)
    $signers=$cms.SignerInfos
    if (!$cms.Detached -or $signers.Count -ne 1 -or $signers[0].DigestAlgorithm.Value -ne '2.16.840.1.101.3.4.2.1') {
        throw 'Expected a single detached SHA-256 signature.'
    }
    $hash=[Security.Cryptography.SHA256]::Create()
    try {$pin=[BitConverter]::ToString($hash.ComputeHash($signers[0].Certificate.RawData)).Replace('-','')}
    finally {$hash.Dispose()}
    if ($pin -ne '5a1b10a2b11d3b752244974b260abccbd5181016ea8551a7233b810d572ae36f') {throw 'Unexpected beta signer.'}
    $expected=@{}
    $dirs=@{}
    foreach ($line in [Text.Encoding]::ASCII.GetString($bytes).TrimEnd().Split([char]10)) {
        if ($line -cnotmatch '^([0-9a-f]{64})  ([A-Za-z0-9._/-]+)$') {throw 'Invalid manifest.'}
        $name=$Matches[2].Replace('/','\')
        $expected.Add($name,$Matches[1])
        while ($name.Contains('\')) {
            $name=[IO.Path]::GetDirectoryName($name)
            $dirs[$name]=$true
        }
    }
    $pending=[Collections.Generic.Stack[string]]::new()
    $pending.Push($PSScriptRoot)
    while ($pending.Count) {
        foreach ($item in Get-ChildItem -LiteralPath $pending.Pop() -Force) {
            $name=$item.FullName.Substring($PSScriptRoot.Length+1)
            if ($item.LinkType -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {throw 'Linked payload refused.'}
            if ($item.PSIsContainer) {
                if (!$dirs.ContainsKey($name)) {throw "Unexpected directory: $name"}
                $pending.Push($item.FullName)
            } elseif ($item.FullName -notin $list,$sig) {
                if (!$expected.ContainsKey($name) -or (Get-FileHash -LiteralPath $item.FullName).Hash -ne $expected[$name]) {
                    throw "Unexpected or changed file: $name"
                }
                $expected.Remove($name)
            }
        }
    }
    if ($expected.Count) {throw 'Incomplete release.'}
}
# Keep shared-runtime retirement and project transactions mutually exclusive.
Test-Release
$installer=Join-Path $PSScriptRoot 'integrations\Install-Runtime.ps1'
$gate=[Threading.Mutex]::new($false,'Local\Nisaba-M11-Setup')
$locked=$false
try {
    $locked=$gate.WaitOne(0)
    if (!$locked) {throw 'Another Nisaba setup is running.'}
    if ($RetireRuntime) {
        $plan=& $installer -Action PreviewRetire
        if (!$Approve) {
            Write-Host $plan
            if ((Read-Host 'Archive this unused runtime? Type YES') -cne 'YES') {return '{"status":"cancelled"}'}
            Test-Release
        }
        return (& $installer -Action Retire)
    }
    $Client=$Client.ToLowerInvariant()
    $project=Join-Path $PSScriptRoot "integrations\$Client\Install-Nisaba.ps1"
    $options=@{Workspace=$Workspace;Memory=$Memory;Repository=$Repository;Plugin=$Plugin}
    if ($SharedMemory) {
        if ($Client -eq 'codex') {throw 'Codex uses -Memory. Share only from another host.'}
        $options.SharedMemory=$true
    }
    if ($Action -eq 'Doctor') {return (& $project @options -Action Doctor)}
    $install=$Action -in 'Preview','Install','Upgrade'
    $plan=if ($Action -in 'Install','Preview') {'Preview'} else {'Preview'+$Action}
    $info=[ordered]@{client=$Client;verified=$true;action=$Action}
    if ($install) {
        $info.runtime=& $installer -Action Preview | ConvertFrom-Json
        if ($PSScriptRoot.StartsWith($Workspace.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase) -or
            $PSScriptRoot -ieq $Workspace.TrimEnd('\')) {throw 'Extract outside the project.'}
    }
    $info.project=& $project @options -Action $plan | ConvertFrom-Json
    $preview=$info|ConvertTo-Json -Depth 8
    if ($Action -eq 'Preview' -or $info.project.status -eq 'absent') {return $preview}
    if (!$Approve) {
        Write-Host $preview
        if ((Read-Host 'Trust this project and approve these changes? Type YES') -cne 'YES') {return '{"status":"cancelled"}'}
        Test-Release
        $again=& $project @options -Action $plan | ConvertFrom-Json
        if (($again|ConvertTo-Json -Depth 8) -cne ($info.project|ConvertTo-Json -Depth 8)) {throw 'Preview changed. Review again.'}
    }
    if ($install) {$info.runtime=& $installer -Action Apply | ConvertFrom-Json}
    $applyAction=if ($Action -eq 'Install') {'Apply'} else {$Action}
    $info.project=& $project @options -Action $applyAction | ConvertFrom-Json
    $info|ConvertTo-Json -Depth 8
} finally {
    if ($locked) {$gate.ReleaseMutex()}
    $gate.Dispose()
}
