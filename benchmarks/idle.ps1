# Developer-only idle sample of a live MCP process. No host account or model turn.
[CmdletBinding()]
param([string]$Runtime,[string]$Workspace,[string]$Output)
$ErrorActionPreference='Stop'
$client='runtime'
. "$PSScriptRoot\..\integrations\Runtime.ps1"
Test-NisabaCore $Runtime
$si=[Diagnostics.ProcessStartInfo]::new()
$launch=Get-NisabaCommand $Runtime @('mcp','--stdio','--workspace',$Workspace,'--context','--memory-host','startup','--repo')
$si.FileName=$launch.command
$si.WorkingDirectory=$Workspace
$si.UseShellExecute=$false
$si.CreateNoWindow=$true
$si.RedirectStandardInput=$true
$si.RedirectStandardOutput=$true
$si.RedirectStandardError=$true
$si.StandardInputEncoding=$utf
foreach ($arg in $launch.args) {$si.ArgumentList.Add($arg)}
$requests=(Get-Content "$PSScriptRoot\..\tests\fixtures\nee-mcp.json" -Raw|ConvertFrom-Json).requests
$proc=[Diagnostics.Process]::Start($si)
try {
    foreach ($request in $requests[0..2]) {$proc.StandardInput.WriteLine(($request|ConvertTo-Json -Depth 10 -Compress))}
    foreach ($i in 1..2) {
        $line=$proc.StandardOutput.ReadLineAsync()
        if (!$line.Wait(2000)) {throw 'Handshake timeout.'}
        $reply=$line.Result|ConvertFrom-Json
        if (!$reply.result) {throw 'Handshake failed.'}
    }
    if ('nisaba_memory' -notin $reply.result.tools.name) {throw 'Expected memory.'}
    $proc.Refresh()
    $before=$proc.TotalProcessorTime
    $timer=[Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds 5
    $proc.Refresh()
    if ($proc.HasExited) {throw 'Server exited early.'}
    $data=@{interval_ms=$timer.ElapsedMilliseconds;cpu_ms=($proc.TotalProcessorTime-$before).TotalMilliseconds
        rss_bytes=$proc.WorkingSet64;peak_bytes=$proc.PeakWorkingSet64;tools=$reply.result.tools.Count}
    $proc.StandardInput.Close()
    if (!$proc.WaitForExit(2000) -or $proc.ExitCode -or $proc.StandardError.ReadToEnd()) {throw 'Shutdown failed.'}
    [IO.File]::WriteAllText($Output,($data|ConvertTo-Json))
    $data|ConvertTo-Json -Compress
} finally {
    if (!$proc.HasExited) {$proc.Kill()}
    $proc.Dispose()
}
