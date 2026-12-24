#requires -Version 7.4
# Developer only. Sign one reviewed release manifest. Never export keys.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Manifest,[Parameter(Mandatory)][string]$Expected)
$ErrorActionPreference='Stop'
$bytes=[IO.File]::ReadAllBytes($Manifest)
if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)) -ne $Expected) {throw 'Review the manifest.'}
$pin='5a1b10a2b11d3b752244974b260abccbd5181016ea8551a7233b810d572ae36f'
$cert=@(Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object {
    $_.HasPrivateKey -and $_.GetCertHashString('SHA256') -eq $pin -and $_.NotAfter -gt (Get-Date)
})
if ($cert.Count -ne 1) {throw 'Local beta signing certificate unavailable.'}
Add-Type -AssemblyName System.Security.Cryptography.Pkcs
$cms=[Security.Cryptography.Pkcs.SignedCms]::new([Security.Cryptography.Pkcs.ContentInfo]::new($bytes),$true)
$signer=[Security.Cryptography.Pkcs.CmsSigner]::new($cert[0])
$signer.IncludeOption=[Security.Cryptography.X509Certificates.X509IncludeOption]::EndCertOnly
$signer.DigestAlgorithm=[Security.Cryptography.Oid]::new('2.16.840.1.101.3.4.2.1')
$cms.ComputeSignature($signer,$true)
$cms.CheckSignature($true)
$out=[IO.File]::Open($Manifest+'.p7s','CreateNew')
try {$data=$cms.Encode(); $out.Write($data,0,$data.Length)} finally {$out.Dispose()}
