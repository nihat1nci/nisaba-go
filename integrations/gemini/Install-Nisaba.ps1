#requires -Version 5.1
# Adapted from NEE f1b786ca install.py and compat/python/hosts.py (Apache-2.0).
# Only the project owns configuration. No marketplace, trust or profile changes.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Workspace,
    [ValidateSet('Preview','Apply','PreviewUpgrade','Upgrade','PreviewRollback','Rollback','Doctor','PreviewUninstall','Uninstall')][string]$Action='Preview',
    [string]$Runtime="$env:LOCALAPPDATA\Programs\Nisaba\v2.0.0-rc.2\nisaba.py",
    [Alias('Extension')][switch]$Plugin,
    [switch]$Memory,
    [switch]$SharedMemory,
    [switch]$Repository
)
$adapter=$PSScriptRoot
$client='gemini'
$share=$SharedMemory.IsPresent
if ($share -and $Memory) {throw 'Choose either isolated or shared memory.'}
if ($share) {$Memory=$true}
. "$PSScriptRoot\..\Project.ps1"
