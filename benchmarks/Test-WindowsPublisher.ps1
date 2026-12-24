#requires -Version 7.4
# Release engineering only. No package code is executed and no trust settings are changed.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Kit,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$PublisherSha256,
    [switch]$RequireWindowsTrust
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
if (!$IsWindows) { throw 'Run on Windows.' }
$root=(Get-Item -LiteralPath $Kit -Force).FullName
for ($here=Get-Item -LiteralPath $root; $here; $here=$here.Parent) {
    if (($here -isnot [IO.DirectoryInfo]) -or ($here.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Use a local, unlinked kit directory.' }
}
if ($root -notmatch '^[A-Za-z]:\\[^:]+$') { throw 'Use a local kit directory.' }

function Read-ReleaseMetadata([string]$Name) {
    $item=Get-Item -LiteralPath (Join-Path $root $Name) -Force
    if ($item.PSIsContainer -or $item.LinkType -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $item.Length -gt 65536) { throw 'Invalid metadata.' }
    return ,([IO.File]::ReadAllBytes($item.FullName))
}
Add-Type -AssemblyName System.Security.Cryptography.Pkcs
$list='SHA256SUMS.txt'
$bytes=Read-ReleaseMetadata $list
$cms=[Security.Cryptography.Pkcs.SignedCms]::new([Security.Cryptography.Pkcs.ContentInfo]::new($bytes), $true)
$cms.Decode((Read-ReleaseMetadata "$list.p7s"))
$cms.CheckSignature($true)
if (!$cms.Detached -or $cms.SignerInfos.Count -ne 1 -or
    $cms.SignerInfos[0].DigestAlgorithm.Value -ne '2.16.840.1.101.3.4.2.1') { throw 'Expected a single detached SHA-256 signature.' }
$cert=$cms.SignerInfos[0].Certificate
if ($cert.GetCertHashString('SHA256') -ne $PublisherSha256) { throw 'Unexpected manifest signer.' }

$expected=@{}
foreach ($line in [Text.Encoding]::ASCII.GetString($bytes).TrimEnd().Split([char]10)) {
    if ($line -cnotmatch '^([0-9a-f]{64})  ([A-Za-z0-9._/-]+)$') { throw 'Malformed manifest.' }
    $expected.Add($Matches[2],$Matches[1])
}
$inventory=$expected.Count
foreach ($required in 'Install-Nisaba.ps1','nisaba_native.pyd') {
    if (!$expected.ContainsKey($required)) { throw 'Missing release entry point.' }
}
$signatures=@()
foreach ($item in Get-ChildItem -LiteralPath $root -Force -Recurse) {
    if ($item.LinkType -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Linked payload.' }
    if ($item.PSIsContainer) { continue }
    $name=[IO.Path]::GetRelativePath($root,$item.FullName).Replace('\','/')
    if ($name -in $list,"$list.p7s") { continue }
    if (!$expected.ContainsKey($name) -or (Get-FileHash -LiteralPath $item.FullName).Hash -ne $expected[$name]) {
        throw "Unexpected or modified file $name"
    }
    $expected.Remove($name)
    if ($name -ne 'nisaba_native.pyd' -and $item.Extension -ne '.ps1') { continue }
    $signature=Get-AuthenticodeSignature -LiteralPath $item.FullName
    $signatures+=[ordered]@{
        file=$name
        status=$signature.Status.ToString()
        pinned=($null -ne $signature.SignerCertificate -and $signature.SignerCertificate.GetCertHashString('SHA256') -eq $PublisherSha256)
        timestamped=($null -ne $signature.TimeStamperCertificate)
    }
}
if ($expected.Count) { throw 'Incomplete release.' }
$chain=[Security.Cryptography.X509Certificates.X509Chain]::new()
try {
    $chain.ChainPolicy.ApplicationPolicy.Add([Security.Cryptography.Oid]::new('1.3.6.1.5.5.7.3.3')) | Out-Null
    if (!$RequireWindowsTrust) {
        $chain.ChainPolicy.DisableCertificateDownloads=$true
        $chain.ChainPolicy.RevocationMode='Offline'
    }
    $trusted=$chain.Build($cert)
    $issues=@($chain.ChainStatus | ForEach-Object { $_.Status.ToString() })
} finally { $chain.Dispose() }
$unverified=@($signatures | Where-Object { $_.status -ne 'Valid' -or !$_.pinned -or !$_.timestamped })
$ready=$trusted -and $cert.Subject -ne $cert.Issuer -and $unverified.Count -eq 0
[ordered]@{manifest='verified'; files=$inventory; publisher_sha256=$cert.GetCertHashString('SHA256')
    chain_status=$issues; trusted_chain=$trusted; expires=$cert.NotAfter.ToString('yyyy-MM-dd')
    signatures=$signatures; windows_trust_ready=$ready} | ConvertTo-Json -Depth 5
if ($RequireWindowsTrust -and !$ready) { throw 'Windows publisher trust, signer identity or timestamp requirements are unmet.' }
