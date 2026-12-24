Nisaba M07 | Windows x64 local test package

Extract the verified ZIP once to %LOCALAPPDATA%\Programs\Nisaba\M07. Keep all files
and subdirectories together. No separate Python installation is required.
From PowerShell 7 in the project you choose, adjust the installation path.

$bin = "$env:LOCALAPPDATA\Programs\Nisaba\M07\nisaba.exe"
& $bin doctor --memory-host local
'{"op":"list"}' | & $bin skills --memory-host local
& $bin mcp --stdio --context

Reuse the open MCP connection for the session. A host label selects a local
namespace. It never signs in to a provider. Keep a unique label per client.
Default MCP exposes no memory or learning. Approvals must be reviewed by
a person. Local state is unencrypted. Use only data you may store locally.

Enable repository scans with --repo only in a trusted project.
See docs/repo.md, docs/context.md, docs/learning.md and docs/memory.md.
The local beta certificate only identifies a private test build. Windows
may report an untrusted publisher. Keep system trust settings intact.
Repository links in developer sections refer to the source checkout.
See LICENSE and the separate third-party notices included with the
memory runtime.
