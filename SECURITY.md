# Security and privacy for v2.0.0-rc.2

## Python correction

The Windows kit uses a private CPython 3.14.11 interpreter with an upstream security backport. [PSF-2026-54](https://github.com/psf/advisory-database/blob/main/advisories/python/PSF-2026-54.json) identifies [CVE-2026-147483](https://www.cve.org/CVERecord?id=CVE-2026-147483) in HTTP response length handling. The [3.14 fix](https://github.com/python/cpython/pull/163469) was merged at `03cc8bb1ea4d62d069124cebba437e2c7145021c`.

During offline assembly, `memory/package.py` removes the original `http/client.pyc` from python314.zip and installs the exact upstream [Lib/http/client.py](https://raw.githubusercontent.com/python/cpython/03cc8bb1ea4d62d069124cebba437e2c7145021c/Lib/http/client.py) under the PSF license. SHA-256 is `3b84db73b3554288c19dde9d73df2fb92803e68af6b4357e99c70ed4097aa44a`. The upstream version string remains 3.14.11. Version-only scanners can still flag it. Only this kit receives the fix. Earlier releases, rollback copies, system interpreters and other software are unchanged. Retest the next official fixed embedded distribution before replacing this pin.

Verify the package inventory, the only matching module in both Python archives and the bytes actually selected by the isolated loader. Run both search and skills reference suites. Removing the library breaks session lookup. Worker socket restrictions remain in place. The offline advisory check uses pinned snapshots and a Python disclosure delta after 8 December 2026. Its scope excludes full historic vulnerability coverage, third-party client internals and an independent system audit.

## Installation trust

- No user signing key or certificate import is required. Run `Connect-Nisaba.ps1` only from a trusted checkout. It relies on the source tree and its pinned ZIP and entry point digests. A modified checkout could replace those checks. The local beta manifest does not confer Windows publisher trust. The seven included PowerShell scripts have no individual Authenticode signatures. If policy blocks a script, stop.
- Obtain the ZIP digest through a trusted channel before extraction. A sidecar from the same untrusted source cannot establish authenticity. Skip any changed package. The installer checks the complete inventory and pinned detached CMS signature before loading adapters.
- This is a local beta signature without public trust or timestamp. The signer expires on 21 January 2027. Never install the certificate as a trusted root or relax execution policy. Keep the original installation and evidence available for review.
- Use a standard Windows account, trusted local storage and a trusted client. Review paths, skills, configuration changes and host permissions. Never commit generated machine-specific settings. Leave scanning and memory disabled unless needed.

## Data and consent

A host controls what reaches the local stdio session and what it sends to a provider. Paths, snippets, messages, notes and suggestions are untrusted data. Review the context before sharing. An activated skill can affect ordering. Nisaba does not collect provider credentials or payment data.

The worker creates a unique working directory under the validated local profile's Temp folder, or directly under the profile if Temp is absent. An existing unsafe Temp entry fails closed. Host TMP and TEMP settings never choose the worker directory. Forced termination can leave private temporary files behind.

Each memory request gets a fresh child with restricted environment, bounded input, a private temporary home and all 37 runtime files rechecked. Audit hooks restrict sockets, processes and file access. This is defense in depth, without an OS-level network sandbox or protection against a hostile process under the same account. Writes require explicit CLI approval bound to the reviewed input and state. Memory over MCP is read-only. Sharing with the Codex namespace requires an explicit option.

Project state, notes and backups use local plaintext. Protect the account and backup directory. Expiry filters reads. Use the [memory guide](docs/memory.md) to review exports, deletion and pruning. Closing a connection discards its scan cache. Removing a project integration retains local data, shared runtime and backups. Review retained copies separately. No automatic upload or deletion occurs.

For a suspected issue, close the client and stop using the affected kit. Report privately to the maintainer with the package hash, OS and redacted reproduction on synthetic data. Exclude credentials, transcripts, paths, project code and raw logs.
