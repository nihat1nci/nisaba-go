#requires -Version 7.4
# Static MSVC target and isolated developer environment from NEE f1b786ca installer/windows/build.ps1.
# Set LIB to x64 MSVC, UCRT and UM libraries. No system Python is required.
[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
if (!$env:CARGO_TARGET_DIR -or !$env:LIB -or $env:RUSTFLAGS -or $env:CARGO_ENCODED_RUSTFLAGS) {
    throw 'Set CARGO_TARGET_DIR and LIB. Remove custom compiler flags.'
}
$previous=$env:CARGO_ENCODED_RUSTFLAGS
$build=$env:PYO3_BUILD_EXTENSION_MODULE
$python=$env:PYO3_NO_PYTHON
try {
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    # Encode one argument per field so paths containing spaces stay intact.
    $flags = @(
        '-Ctarget-feature=+crt-static', '-Clinker=rust-lld', '-Clink-arg=/Brepro', '-Clink-arg=/DEBUG:NONE',
        "--remap-path-prefix=$HOME=/user",
        "--remap-path-prefix=$([IO.Path]::GetFullPath($cargoHome))=/cargo",
        "--remap-path-prefix=$([IO.Path]::GetFullPath($env:CARGO_TARGET_DIR))=/target",
        "--remap-path-prefix=$((Resolve-Path (Join-Path $PSScriptRoot '../..')).Path)=/nisaba"
    )
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    $env:PYO3_BUILD_EXTENSION_MODULE='1'
    $env:PYO3_NO_PYTHON='1'
    & cargo build --offline --locked --release --target x86_64-pc-windows-msvc -p nisaba-python
    if ($LASTEXITCODE) {throw 'Windows Rust module build failed.'}
    Get-FileHash -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'x86_64-pc-windows-msvc\release\nisaba_native.dll')
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS=$previous
    $env:PYO3_BUILD_EXTENSION_MODULE=$build
    $env:PYO3_NO_PYTHON=$python
}
