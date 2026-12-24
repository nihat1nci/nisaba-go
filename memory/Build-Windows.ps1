#requires -Version 7.4
# Windows GNU private beta release, run at the repo root in the Rust build environment.
$ErrorActionPreference='Stop'
if (!$env:CARGO_TARGET_DIR) {throw 'Set CARGO_TARGET_DIR to an absolute build directory.'}
$rc=(Resolve-Path -LiteralPath 'memory\windows.rc').Path
# Cargo caches rustc arguments, not the contents of a linker input.
$resource=Join-Path $env:CARGO_TARGET_DIR ("nisaba-"+(Get-FileHash $rc).Hash+".o")
[void][IO.Directory]::CreateDirectory($env:CARGO_TARGET_DIR)
& windres.exe -i $rc -O coff -o $resource
if ($LASTEXITCODE) {throw 'Windows version resource failed.'}
& cargo rustc --locked --offline --release --bin nisaba -- -C link-arg=$resource
if ($LASTEXITCODE) {throw 'Windows build failed.'}
$bin=Get-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'release\nisaba.exe')
if ($bin.VersionInfo.FileVersion -ne '0.1.0.9') {throw 'Release version mismatch.'}
Get-FileHash -LiteralPath $bin.FullName
