# Shared M08/M09 transaction adapted from NEE f1b786ca install.py and hosts.py (Apache-2.0).
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$utf=[Text.UTF8Encoding]::new($false,$true)
$pin='149a8e6551451feb85eecad994ed3ae4fb432f3306096b38a3663c020e010c3a'
$beta='c5a82a27c8413563a156646f2384b878b1406917b4d1349bb6af338e28023788'
$prior='bc3fb219c447aca00f3b3c7265dc70479c1b52af8bb28940e427a976ee3bd0cc'
$lf=[string][char]10
function Get-NisabaHash([byte[]]$Bytes) {
    $algo=[Security.Cryptography.SHA256]::Create()
    try {[BitConverter]::ToString($algo.ComputeHash($Bytes)).Replace('-','').ToLowerInvariant()}
    finally {$algo.Dispose()}
}
function Assert-NisabaPath([string]$Path) {
    if ($Path -notmatch '^[a-zA-Z]:\\[^:]+$' -or $Path -match '[\x00-\x1f]|[. ](\\|$)' -or
        $Path -match '(^|\\)\.\.?(\\|$)' -or $Path.Contains('/') -or [IO.Path]::GetFullPath($Path) -cne $Path) {
        throw 'Expected an absolute local path without traversal or device paths.'
    }
    $at=$Path.Substring(0,3)
    foreach ($name in $Path.Substring(3).Split('\')) {
        $at=Join-Path $at $name
        try { $attrs=[IO.File]::GetAttributes($at) }
        catch [IO.FileNotFoundException],[IO.DirectoryNotFoundException] { break }
        if ($attrs -band [IO.FileAttributes]::ReparsePoint) {throw 'Linked path refused.'}
    }
}
function Read-NisabaFile([string]$Path) {
    Assert-NisabaPath $Path
    if ([IO.Directory]::Exists($Path)) {throw 'Expected a file.'}
    if (![IO.File]::Exists($Path)) {return $null}
    $item=Get-Item -LiteralPath $Path -Force
    if ($item.LinkType -or $item.Length -gt 1048576) {throw 'Unexpected link or size.'}
    return ,([IO.File]::ReadAllBytes($Path))
}
function Get-NisabaDigest($Bytes) {
    if ($null -eq $Bytes) {return 'absent'}
    Get-NisabaHash $Bytes
}
function Set-NisabaFile([string]$Path,$Bytes,[string]$Expected) {
    Assert-NisabaPath $Path
    $dir=Split-Path -Parent $Path
    [void][IO.Directory]::CreateDirectory($dir)
    Assert-NisabaPath $Path
    if ((Get-NisabaDigest (Read-NisabaFile $Path)) -cne $Expected) {throw 'Concurrent edit.'}
    if ($null -eq $Bytes) {
        if ($Expected -ne 'absent') {[IO.File]::Delete($Path)}
        return
    }
    $tmp=Join-Path $dir ('.nisaba-'+[guid]::NewGuid().ToString('N')+'.tmp')
    $stream=[IO.File]::Open($tmp,'CreateNew','Write','None')
    try {
        try {$stream.Write($Bytes,0,$Bytes.Length); $stream.Flush($true)}
        finally {$stream.Dispose()}
        if ((Get-NisabaDigest (Read-NisabaFile $Path)) -cne $Expected) {throw 'Concurrent edit before publish.'}
        if ($Expected -eq 'absent') {[IO.File]::Move($tmp,$Path)}
        else {[IO.File]::Replace($tmp,$Path,[NullString]::Value)}
    } finally {if ([IO.File]::Exists($tmp)) {[IO.File]::Delete($tmp)}}
}
function Test-NisabaCore([string]$Exe) {
    Assert-NisabaPath $Exe
    $item=Get-Item -LiteralPath $Exe -Force
    if ($item.PSIsContainer -or $item.LinkType) {throw 'Unverified Nisaba runtime.'}
    $actual=(Get-FileHash -LiteralPath $Exe).Hash
    $memoryPin='f026cb884a7b563245c2c45b888d6f0899f2dcf389244be9a0e6a07bd308c1ad'
    if ($item.Name -ieq 'nisaba.py' -and $actual -eq $beta) {
        $module=Join-Path $item.DirectoryName 'nisaba_native.pyd'
        Assert-NisabaPath $module
        $expected='c31c37e85ae545cc50ff6f78875064b3a4289b9df5944f9c3f1e364173a6b2d1'
        # Only a project transaction can restore the exact M10/M11/M12 or RC1 installation.
        if ($client -ne 'runtime' -and $item.Directory.Name -in 'M10-0.1.0','M11-0.1.0') {
            $expected='8f3b1ff1c49b8ee04864dca597af7ba13f41c211793b18d4395320a042298608'
        } elseif ($client -ne 'runtime' -and $item.Directory.Name -ieq 'M12-0.1.0') {
            $expected='6517f4bf6f8f5b47730db18b554fea86fe8805cbde67bda06df5662627b568ee'
            $memoryPin='f4e0def8274f947464e797479095ff9821f59306397bcda1b581d5e5658f2544'
        } else {
            if ($client -ne 'runtime' -and $item.Directory.Name -ieq 'v2.0.0-rc.1') {
                $expected='e15b90af94e48369e9d404a41f56b67bc5b191cbca8d7be30735cf8df4d02fe0'
            }
            $memoryPin='0cf7b16c751e50c6db7d785880607de13c4bfa5e3a8d58a898b0f9e89cc7654b'
        }
        if ((Get-Item -LiteralPath $module -Force).LinkType -or
            (Get-FileHash -LiteralPath $module).Hash -ne $expected) {throw 'Unverified Rust module.'}
    } elseif ($client -in 'gemini','runtime' -or $item.Name -ine 'nisaba.exe' -or
        $actual -notin @($prior,$pin) -or ($client -eq 'claude' -and $actual -eq $pin)) {
        throw 'Unverified Nisaba runtime.'
    }
    if ($actual -in @($beta,$prior)) {
        $manifest=Read-NisabaFile (Join-Path (Split-Path $Exe) 'memory\runtime.sha256')
        if ((Get-NisabaHash $manifest) -ne $memoryPin) {throw 'Memory manifest mismatch.'}
        $dir=Join-Path $item.DirectoryName 'nisaba-hermes'
        Assert-NisabaPath $dir
        $rows=$utf.GetString($manifest).Trim().Split($lf)
        if (@(Get-ChildItem -LiteralPath $dir -Force).Count -ne $rows.Count) {throw 'Unexpected memory runtime.'}
        foreach ($row in $rows) {
            $digest,$name=$row.Trim() -split '  ',2
            $file=Join-Path $dir $name
            Assert-NisabaPath $file
            if ((Get-Item -LiteralPath $file -Force).LinkType -or (Get-FileHash -LiteralPath $file).Hash -ne $digest) {throw 'Memory runtime mismatch.'}
        }
    }
}
function Get-NisabaCommand([string]$Exe,[string[]]$Vector) {
    if ([IO.Path]::GetFileName($Exe) -ieq 'nisaba.py') {
        $Vector=@('-I','-S','-B','-X','utf8',$Exe)+$Vector
        $Exe=Join-Path (Split-Path $Exe) 'nisaba-hermes\python.exe'
    }
    [ordered]@{command=$Exe;args=$Vector}
}
function Measure-NisabaCore([string]$Exe,[string[]]$Arguments) {
    # Use the same stdio exchange as the host. A separate doctor process
    # can start quickly while the configured MCP connection remains slow.
    $si=[Diagnostics.ProcessStartInfo]::new()
    $launch=Get-NisabaCommand $Exe $Arguments
    $si.FileName=$launch.command
    $si.WorkingDirectory=$root
    $si.UseShellExecute=$false
    $si.CreateNoWindow=$true
    $si.RedirectStandardInput=$true
    $si.RedirectStandardOutput=$true
    $si.RedirectStandardError=$true
    # All elements are flags, validated identifiers or absolute non-root paths.
    if ($launch.args -match '["\r\n]|\\$') {throw 'Unexpected MCP arguments.'}
    $si.Arguments='"'+($launch.args -join '" "')+'"'
    $requests=@(
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"nisaba_setup","version":"0.1.0"}}}',
        '{"jsonrpc":"2.0","method":"notifications/initialized"}',
        '{"jsonrpc":"2.0","id":2,"method":"tools/list"}',
        '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"nisaba_doctor","arguments":{}}}'
    )
    # .NET Framework can flush a BOM as soon as it opens the pipe.
    $legacy=$PSVersionTable.PSVersion.Major -lt 7
    if ($legacy) {$encoding=[Console]::InputEncoding; [Console]::InputEncoding=$utf}
    try {
        $timer=[Diagnostics.Stopwatch]::StartNew()
        $proc=[Diagnostics.Process]::Start($si)
    } finally {if ($legacy) {[Console]::InputEncoding=$encoding}}
    try {
        if ($timer.ElapsedMilliseconds -ge 2000) {throw 'Core failed the 2 s local startup check. Project unchanged.'}
        foreach ($request in $requests) {$proc.StandardInput.WriteLine($request)}
        $proc.StandardInput.Close()
        $responses=@()
        foreach ($id in 1,2,3) {
            $line=$proc.StandardOutput.ReadLineAsync()
            $remaining=2000-[int]$timer.ElapsedMilliseconds
            if ($remaining -le 0 -or !$line.Wait($remaining)) {throw 'MCP startup timed out.'}
            $responses+=$line.Result
        }
        $ms=$timer.ElapsedMilliseconds
        foreach ($id in 1,2,3) {
            $reply=$responses[$id-1]|ConvertFrom-Json
            if ($reply.id -ne $id -or $reply.jsonrpc -ne '2.0' -or !$reply.result) {throw 'Invalid MCP startup response.'}
            $responses[$id-1]=$reply.result
        }
        $tools=$responses[1].tools.name
        $health=$responses[2].content[0].text|ConvertFrom-Json
        if ($ms -ge 2000 -or !$proc.WaitForExit(2000) -or $proc.ExitCode -ne 0 -or
            $proc.StandardError.ReadToEnd().Length -or $proc.StandardOutput.ReadToEnd().Length -or
            $responses[0].protocolVersion -ne '2025-11-25' -or !$health.ready -or
            'nisaba_context' -notin $tools -or 'nisaba_plan' -notin $tools -or
            $Repository.IsPresent -ne ('nisaba_repo' -in $tools) -or
            $Memory.IsPresent -ne ('nisaba_memory' -in $tools) -or
            ($Memory -and $health.capabilities.hermes -ne 'supported')) {
            throw 'Invalid or slow local MCP installation. Project unchanged.'
        }
        return $ms
    } finally {
        if (!$proc.HasExited) {$proc.Kill()}
        $proc.Dispose()
    }
}
if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or ![Environment]::Is64BitProcess -or
    [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString() -ne 'X64') {
    throw 'This package supports Windows x64 only.'
}
