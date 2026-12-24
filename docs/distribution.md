# Windows x64 private beta distribution

The supported local kit contains Codex, Claude Code and Gemini CLI project adapters, their skills and optional native integration layouts, the pinned Rust module, the isolated interpreter and the original memory snapshot. See [installation and removal](../integrations/README.windows.txt). No hosted build, auto-update, download script, elevated step, credential, telemetry or resident service is involved. Other platforms and architectures await their own builds and clean tests.

## Release inputs

Use a trusted checkout with the exact source bytes, including Cargo.lock, the [approved Windows build](rust-core.md), the signed v2.0.0-rc.2 nisaba_native.pyd and the verified 37-file memory runtime. The Rust module adds a typed context ranking preference. The private 3.14.11 standard library replaces `http/client.pyc` with the [PSF fix](../SECURITY.md). Use `memory/package.py` with the [pinned inputs](memory-sources.md#developer-build-and-replay) to rebuild the helper before staging. The runtime digest must match `memory/runtime.sha256`. The M12 bridge defers SQLite until a session database is used. The three upstream event loop functions import asyncio on demand. Each worker launch still verifies all 37 files. The previous RC1 installation stays available for rollback. Rolling back to older builds restores their temporary directory behavior and their version of Python. The developer environment needs Python 3.12, Rust 1.95 with the frozen Cargo cache and 64-bit PowerShell 7.4 or later. Only release maintainers need the local signing certificate. Never copy private keys or give signing access to a pull request. The signature is a detached SHA-256 CMS signature pinned to the local beta certificate. There is no public chain or timestamp. Check the ZIP against a separately trusted digest before running any extracted script, including the verifier itself. Do not change execution policies.

Run these commands at the repository root. Use new absolute paths for the stage and output ZIP. Inspect the manifest, compare input pins and supply its reviewed SHA-256 as `$reviewed`.

```powershell
& $py -I -S -B -X utf8 benchmarks\package_release.py stage $native $runtime $stage
Get-Content "$stage\SHA256SUMS.txt"
.\benchmarks\Sign-Release.ps1 -Manifest "$stage\SHA256SUMS.txt" -Expected $reviewed
& $py -I -S -B -X utf8 benchmarks\package_release.py seal $stage $zip
Get-FileHash $zip
```

Repeat into another fresh directory. Compare both complete archives and their SHA-256 sidecars. The packer fixes entry order, timestamps and compression. Reproducibility is scoped to the approved signed inputs and the same build tool versions. CycloneDX lists the frozen Windows Rust graph including build dependencies, the Python distribution, memory source revision, YAML library and individual helper hashes. The signed inventory covers the remaining files. The installer validates that inventory before loading adapters. Configuration rollback uses per-project receipts and content-addressed backups. Keep earlier runtimes for rollback. A failed project operation may leave a verified per-user runtime available for retry. Close clients before switching versions.

## Check a trusted checkout

Use a standard account and fresh output paths. The first two tests use synthetic local profiles. They test cancellation, repeated installs, eight MCP tools for each client, isolated notes and rejection of modified archives, installers and payloads. Plugin mode checks the server configuration only. Installing a native host plugin is a separate action.

```powershell
& $py -I -B -X utf8 benchmarks\connect.py $zip "$output\project"
& $py -I -B -X utf8 benchmarks\connect.py $zip "$output\plugin" --shell powershell.exe --plugin
```

On Windows with PowerShell 7.4+, check an extracted kit from the trusted release against a separately verified **signer certificate** SHA-256. Do not use the ZIP hash as the signer pin.

```powershell
.\benchmarks\Test-WindowsPublisher.ps1 -Kit $kit -PublisherSha256 $signerPin
```

A verified manifest only establishes integrity against that pin. The report separately checks the code signing chain and the Authenticode status of PowerShell files and the Rust module. Use `-RequireWindowsTrust` only when testing the timestamped Windows publisher profile. It checks the local chain with online revocation enabled and rejects RC2 by design. Results describe the current PC. The check never installs a certificate or executes the extracted scripts.

## Local release matrix

Run sequentially as a standard user. Use an empty output path for each command. A fresh profile with a restricted executable search path tests the installer without developer tools on PATH. Record the Windows host and account limitations. Run the matrix on a separate clean machine before extending the beta claim to other machines. A local run requires no GitHub Actions permissions or secrets. No workflow runs on push.

```powershell
foreach ($client in 'codex','claude','gemini') {
    & $ps51 -NoProfile -NonInteractive -File benchmarks\install.ps1 -Archive $zip -Sha256 $digest -Client $client -Output "$qa\$client"
    if ($LASTEXITCODE) {throw "Failed $client"}
}
& $pwsh -NoProfile -NonInteractive -File benchmarks\release_guards.ps1 -Archive $zip -Digest $digest -Previous $rc1Zip -PreviousDigest $rc1Digest -Output "$qa\guards"
```

Also run the three real-host smoke suites from M08–M10 against a fresh installation, the startup benchmark and the five-second idle sample in `benchmarks/idle.ps1`. Use isolated test homes, no model calls and no provider credentials. Host discovery time includes the client. The 2 s gate measures creation through MCP initialization, tool listing and doctor on the same connection. Install time includes verification and writes. No artificial warm-up or timeout increase is permitted in these measurements.

## NEE reuse

Source snapshot `f1b786ca6a5fe15c07249aa72937aa207cf31102` includes the local work after `c620804a395ca2da969b1f855dedcb2399727ca6` (Apache-2.0). The [reuse notes](release.md#what-carries-over) and M11 source evidence track the selection.

- Adapted `compat/python/sbom.py` for the actual Windows PyO3 dependency graph and pinned memory bundle. The old standalone SQLite build inventory would misdescribe this package.
- Reused the M08–M10 host transactions based on `install.py` and `compat/python/hosts.py`. Retained project isolation, reversible backups, guards for changed files and a preview before approval. Reused the M10 packer and launch probe.
- Adapted exact-inventory, no-link and negative tests from `tools/verify_artifact.py`, `tools/check_artifact_guards.py`, `crates/core/examples/setup_guard.rs`, `installer/windows/test_guard.ps1` and `tests/test_installed.py`. Used Windows PowerShell and built-in cryptography to avoid a separate installer runtime. Kept the project-specific health probes and isolated host fixtures. No legacy UI, launcher, dependency installer, EFS changes or machine trust changes.
