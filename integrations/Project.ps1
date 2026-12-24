. "$PSScriptRoot\Runtime.ps1"
function Add-NisabaServer([string]$Text,[string]$Exe,[string[]]$Vector) {
    # Preserve existing JSON values including the spelling of large numbers.
    # Refuse duplicate / case-ambiguous keys instead of silently merging them.
    if ($null -eq $original) {$Text='{}'}
    $spec=Get-NisabaCommand $Exe $Vector
    if ($client -eq 'claude') {$spec.type='stdio'}
    $entry='"nisaba_v2":'+($spec|ConvertTo-Json -Depth 4 -Compress)
    if ($PSVersionTable.PSVersion.Major -lt 7) {
        # Windows PowerShell lacks JsonDocument. Read keys with the .NET JSON
        # reader, then insert into the original string without coercing numbers.
        Add-Type -AssemblyName System.Runtime.Serialization
        function Get-NisabaKeys($node) {
            if ($node.GetAttribute('type') -cne 'object') {throw 'Expected a JSON object.'}
            $map=@{}
            foreach ($child in $node.ChildNodes) {
                $name=if ($child.HasAttribute('item')) {$child.GetAttribute('item')} else {$child.LocalName}
                if ($map.ContainsKey($name)) {throw 'Duplicate configuration key.'}
                if ($name -ieq 'mcpServers' -and $name -cne 'mcpServers') {throw 'Ambiguous configuration.'}
                $map[$name]=$child
            }
            return $map
        }
        [void]($Text|ConvertFrom-Json -ErrorAction Stop)
        $reader=[Runtime.Serialization.Json.JsonReaderWriterFactory]::CreateJsonReader(
            $utf.GetBytes($Text),[Xml.XmlDictionaryReaderQuotas]::Max)
        $doc=[Xml.XmlDocument]::new()
        try {$doc.Load($reader)} finally {$reader.Dispose()}
        $keys=Get-NisabaKeys $doc.DocumentElement
        if ($keys.ContainsKey('mcpServers')) {
            $keys=Get-NisabaKeys $keys['mcpServers']
            if (@($keys.Keys -match '^nisaba[_-]v2$').Count) {throw 'Unmanaged MCP server.'}
            $found=[regex]::Matches($Text,'(?<!\\)"mcpServers"\s*:\s*\{')
            if ($found.Count -ne 1) {throw 'Ambiguous MCP server location.'}
            $pos=$found[0].Index+$found[0].Length
        } else {
            $pos=$Text.IndexOf('{')+1
            $entry='"mcpServers":{'+$entry+'}'
        }
        if ($keys.Count) {$entry+=','}
        $result=$Text.Insert($pos,$entry)
        $parsed=$result|ConvertFrom-Json -ErrorAction Stop
        if ($parsed.mcpServers.nisaba_v2.command -cne $spec.command) {throw 'Invalid MCP configuration.'}
        return $result
    }
    $doc=[Text.Json.JsonDocument]::Parse($Text)
    try {
        $names=@{}
        $servers=@()
        $fields=@()
        foreach ($field in $doc.RootElement.EnumerateObject()) {
            if ($names.ContainsKey($field.Name)) {throw 'Duplicate configuration key.'}
            $names[$field.Name]=$true
            if ($field.Name -ieq 'mcpServers') {
                if ($field.Name -cne 'mcpServers') {throw 'Ambiguous configuration.'}
                $seen=@{}
                foreach ($server in $field.Value.EnumerateObject()) {
                    if ($server.Name -match '^nisaba[_-]v2$' -or $seen.ContainsKey($server.Name)) {
                        throw 'Duplicate or unmanaged MCP server.'
                    }
                    $seen[$server.Name]=$true
                    $servers+=$server.ToString()
                }
            } else {$fields+=$field.ToString()}
        }
        $servers+=$entry
        $fields+='"mcpServers":{'+($servers -join ',')+'}'
        return '{'+($fields -join ',')+'}'+$lf
    } finally {$doc.Dispose()}
}
Assert-NisabaPath $Workspace
$root=(Get-Item -LiteralPath $Workspace -Force).FullName.TrimEnd('\')
if (![IO.Directory]::Exists($root) -or $root.Length -lt 4 -or $root -ieq $HOME -or
    $root -ieq "$HOME\.gemini" -or $root -ieq $env:GEMINI_CLI_HOME -or
    $root -ieq $env:CLAUDE_CONFIG_DIR -or $root -ieq "$HOME\.claude" -or
    $root -ieq $env:USERPROFILE -or $root -ieq $env:CODEX_HOME -or $root -ieq "$HOME\.codex") {
    throw 'Choose a project directory, never a global profile.'
}
$id=Get-NisabaHash ($utf.GetBytes($root.ToLowerInvariant()))
$jsonClient=$client -ne 'codex'
$store=Join-Path $env:LOCALAPPDATA "Nisaba\$client-projects\$id"
if ($store.StartsWith($root+'\',[StringComparison]::OrdinalIgnoreCase)) {throw 'Backup must be outside the workspace.'}
$record=Join-Path $store 'active.json'
$cfg=Join-Path $root '.codex\config.toml'
$files=@($cfg,(Join-Path $root '.agents\skills\nisaba-v2\SKILL.md'),(Join-Path $root '.agents\skills\nisaba-v2\agents\openai.yaml'))
if ($client -eq 'gemini') {
    $cfg=Join-Path $root '.gemini\settings.json'
    $files=@($cfg,(Join-Path $root '.gemini\skills\nisaba-maestro\SKILL.md'))
} elseif ($client -eq 'claude') {
    $cfg=Join-Path $root '.mcp.json'
    $files=@($cfg,(Join-Path $root '.claude\skills\nisaba-v2\SKILL.md'))
}
$remove=$Action -in 'PreviewUninstall','Uninstall'
$upgrade=$Action -in 'PreviewUpgrade','Upgrade'
$rollback=$Action -in 'PreviewRollback','Rollback'
$apply=$Action -in 'Apply','Uninstall','Upgrade','Rollback'
function Get-ProjectArguments {
    $arguments=@('mcp','--stdio','--workspace',$root,'--context')
    $namespace=if ($jsonClient -and !$share) {"$client-local"}else{'codex-local'}
    if ($Memory) {$arguments+=@('--memory-host',$namespace)}
    if ($Repository) {$arguments+='--repo'}
    return ,$arguments
}
$arguments=Get-ProjectArguments
$raw=Read-NisabaFile $record
if ($null -eq $raw -and $remove) {return '{"status":"absent"}'}
$before=@{}
$after=@{}
$receipt=$null
$original=$null
if (($upgrade -or $rollback -or $Action -eq 'Doctor') -and $null -eq $raw) {throw 'No installed project.'}
if ($null -ne $raw) {
    $receipt=$utf.GetString($raw)|ConvertFrom-Json
    if ($receipt.schema -ne 1 -or $receipt.project -cne $id -or $receipt.original -notmatch '^(absent|[0-9a-f]{64})$') {
        throw 'Invalid project receipt.'
    }
    if ($receipt.plugin) {$files=@($cfg)}
    if ($receipt.digests.Count -ne $files.Count) {throw 'Invalid receipt length.'}
    for ($i=0;$i -lt $files.Count;$i++) {
        $before[$i]=Read-NisabaFile $files[$i]
        if ($null -eq $before[$i] -or (Get-NisabaHash $before[$i]) -cne $receipt.digests[$i]) {
            throw 'Managed file changed. Preserve the edits and reconcile with the backup.'
        }
        $after[$i]=$null
    }
    if ($rollback -or $Action -eq 'Doctor') {
        if ($rollback) {
            if (!$receipt.PSObject.Properties['previous'] -or $receipt.previous -cnotmatch '^[0-9a-f]{64}$') {
                throw 'No prior upgrade. Use Uninstall to restore the original project.'
            }
            $saved=Read-NisabaFile (Join-Path $store ($receipt.previous+'.bak'))
            if ((Get-NisabaDigest $saved) -cne $receipt.previous) {throw 'Damaged rollback receipt.'}
            $old=$utf.GetString($saved)|ConvertFrom-Json
            if ($old.schema -ne 1 -or $old.project -cne $id -or $old.original -cne $receipt.original -or
                $old.plugin -ne $receipt.plugin -or $old.digests.Count -ne $files.Count) {throw 'Invalid rollback receipt.'}
            for ($i=0;$i -lt $files.Count;$i++) {
                $digest=$old.digests[$i]
                if ($digest -cnotmatch '^[0-9a-f]{64}$') {throw 'Invalid rollback digest.'}
                $after[$i]=Read-NisabaFile (Join-Path $store ($digest+'.bak'))
                if ((Get-NisabaDigest $after[$i]) -cne $digest) {throw 'Damaged rollback file.'}
            }
            $receipt=$old
        }
        $Runtime=$receipt.runtime
        $Memory=$receipt.memory
        $Repository=$receipt.repo
        $Plugin=$receipt.plugin
        $share=$receipt.shared
        $arguments=Get-ProjectArguments
        Test-NisabaCore $Runtime
        if (!$rollback) {
            return (@{status='ready';runtime=$Runtime;start_ms=(Measure-NisabaCore $Runtime $arguments)}|ConvertTo-Json -Compress)
        }
    }
    if (!$remove -and !$upgrade -and !$rollback) {
        if (($jsonClient -and $receipt.shared -ne $share) -or $receipt.plugin -ne $Plugin.IsPresent -or $receipt.memory -ne $Memory.IsPresent -or
            $receipt.repo -ne $Repository.IsPresent -or $receipt.runtime -ine $Runtime) {throw 'Installation differs. Review and uninstall first.'}
        Test-NisabaCore $Runtime
        if ($apply) {[void](Measure-NisabaCore $Runtime $arguments)}
        return '{"status":"present"}'
    }
    if ($upgrade -and $receipt.plugin -ne $Plugin.IsPresent) {throw 'Uninstall before switching skill layout.'}
    if (!$rollback -and $receipt.original -ne 'absent') {
        $after[0]=Read-NisabaFile (Join-Path $store ($receipt.original+'.bak'))
        if ((Get-NisabaDigest $after[0]) -cne $receipt.original) {throw 'Missing or damaged backup.'}
    }
    $original=$after[0]
}
if (!$remove -and !$rollback) {
    Assert-NisabaPath $Runtime
    if (!$apply -and ![IO.File]::Exists($Runtime)) {
        Test-NisabaCore (Join-Path (Split-Path $PSScriptRoot) 'nisaba.py')
    } else {Test-NisabaCore $Runtime}
    if ($Runtime.StartsWith($root+'\',[StringComparison]::OrdinalIgnoreCase)) {throw 'Keep the trusted runtime outside the project.'}
    if (!$upgrade) {
        $before[0]=Read-NisabaFile $cfg
        $original=$before[0]
    }
    if ($client -eq 'gemini') {
        if ($root.Contains('$') -or $Runtime.Contains('$')) {throw 'Ambiguous Gemini variable expansion.'}
        $aliasSkill=Join-Path $root '.agents\skills\nisaba-maestro\SKILL.md'
        if ($null -ne (Read-NisabaFile $aliasSkill)) {throw 'Conflicting Gemini skill alias.'}
    }
    $launch=Get-NisabaCommand $Runtime $arguments
    $text=''
    if ($null -ne $original) {$text=$utf.GetString($original)}
    if ($jsonClient) {
        $after[0]=$utf.GetBytes((Add-NisabaServer $text $Runtime $arguments))
    } else {
        if ($text -match '(?i)nisaba[_-]v2|(?m)^\s*mcp_servers\s*=|"""|\x27\x27\x27|\x00') {throw 'Ambiguous or conflicting Codex configuration.'}
        $command=ConvertTo-Json -InputObject $launch.command -Compress
        $vector=ConvertTo-Json -InputObject $launch.args -Compress
        $block=@('# Nisaba v2 managed MCP','[mcp_servers.nisaba_v2]',"command = $command","args = $vector",'') -join $lf
        if ($text.Length -and !$text.EndsWith($lf)) {$text+=$lf}
        $after[0]=$utf.GetBytes($text+$block)
    }
    if ($after[0].Length -gt 1048576) {throw 'Project configuration too large.'}
    if ($Plugin) {
        if ($jsonClient -and !$upgrade -and $null -ne (Read-NisabaFile $files[1])) {throw 'A project skill already exists.'}
        $files=@($cfg)
    }
    else {
        $skill=Join-Path $adapter 'plugins\nisaba-v2\skills\nisaba-v2'
        $source=@('', 'SKILL.md', 'agents\openai.yaml')
        $expected=@('','5abe0965445cc1a379a64b1366195351fe99109c96d469063042f399d9dd34e2','ca1f7319b8fde3321bf36efee39fbe1f31d34796299177ba393141479ae84370')
        if ($client -eq 'gemini') {
            $skill=Join-Path $adapter 'nisaba-v2\skills\nisaba-maestro'
            $expected=@('','9c2dd80e4cb8c59bd89aa7c281995dc64616dc5cd75b73c4750ccbfb4074a6e2')
        } elseif ($client -eq 'claude') {
            $skill=Join-Path $adapter 'plugins\nisaba-v2\skills\maestro'
            $expected=@('','987a781f946c389209e069fb10180e35f00083ef11b340437b5b203e68296f2f')
        }
        for ($i=1;$i -lt $files.Count;$i++) {
            if (!$upgrade) {
                $before[$i]=Read-NisabaFile $files[$i]
                if ($null -ne $before[$i]) {throw 'An unmanaged skill exists.'}
            }
            $after[$i]=Read-NisabaFile (Join-Path $skill $source[$i])
            if ($null -eq $after[$i]) {throw 'Missing skill file.'}
            $normalized=$utf.GetString($after[$i]).Replace(([string][char]13+$lf),$lf)
            if ((Get-NisabaHash ($utf.GetBytes($normalized))) -cne $expected[$i]) {throw 'Unexpected skill content.'}
        }
    }
}
$preview=[ordered]@{
    status='preview'; action=$Action; files=$files; configBefore=(Get-NisabaDigest $before[0])
    backup=$store; runtime=if($remove){$receipt.runtime}else{$Runtime}
    plugin=if($remove){$receipt.plugin}else{$Plugin.IsPresent}
    memory=if($remove){$receipt.memory}else{$Memory.IsPresent}
    repository=if($remove){$receipt.repo}else{$Repository.IsPresent}
}
if ($jsonClient) {$preview.shared=if ($remove) {$receipt.shared}else{$share}}
$preview.change=if ($remove) {'Restore previous configuration and remove managed skill if present'}
elseif ($rollback) {'Restore the previous verified installation and its configuration'}
else {
    @{addServer='nisaba_v2';type='stdio';command=$launch.command;args=$launch.args;addProjectSkill=(!$Plugin)}
}
if ($upgrade -and $receipt.runtime -ieq $Runtime -and $receipt.memory -eq $Memory.IsPresent -and
    $receipt.repo -eq $Repository.IsPresent -and $receipt.shared -eq $share -and
    !(Compare-Object $receipt.digests @(for ($i=0;$i -lt $files.Count;$i++) {Get-NisabaDigest $after[$i]}))) {
    return '{"status":"present"}'
}
if (!$apply) {return ($preview|ConvertTo-Json -Depth 5 -Compress)}
if (!$remove) {$preview.start_ms=Measure-NisabaCore $Runtime $arguments}
Assert-NisabaPath $store
[void][IO.Directory]::CreateDirectory($store)
$lock=Join-Path $store 'writer.lock'
Assert-NisabaPath $lock
$owner=[IO.File]::Open($lock,'OpenOrCreate','ReadWrite','None')
try {
    if ((Get-NisabaDigest (Read-NisabaFile $record)) -cne (Get-NisabaDigest $raw)) {throw 'Concurrent project install.'}
    $digests=@()
    for ($i=0;$i -lt $files.Count;$i++) {
        if ($null -ne $before[$i]) {
            $hash=Get-NisabaHash $before[$i]
            $copy=Join-Path $store ($hash+'.bak')
            if ($null -eq (Read-NisabaFile $copy)) {Set-NisabaFile $copy $before[$i] 'absent'}
            if ((Get-NisabaDigest (Read-NisabaFile $copy)) -cne $hash) {throw 'Backup verification failed.'}
        }
        $digests+=Get-NisabaDigest $after[$i]
    }
    $newReceipt=$null
    if ($rollback) {$newReceipt=$saved}
    elseif (!$remove) {
        $data=@{schema=1;project=$id;original=(Get-NisabaDigest $original);runtime=$Runtime
            digests=$digests;shared=$share;plugin=$Plugin.IsPresent;memory=$Memory.IsPresent;repo=$Repository.IsPresent}
        if ($upgrade) {
            $data.previous=Get-NisabaHash $raw
            $copy=Join-Path $store ($data.previous+'.bak')
            if ($null -eq (Read-NisabaFile $copy)) {Set-NisabaFile $copy $raw 'absent'}
            if ((Get-NisabaDigest (Read-NisabaFile $copy)) -cne $data.previous) {throw 'Receipt backup failed.'}
        }
        $newReceipt=$utf.GetBytes(($data|ConvertTo-Json -Compress))
    }
    $done=0
    try {
        for ($i=0;$i -lt $files.Count;$i++) {
            Set-NisabaFile $files[$i] $after[$i] (Get-NisabaDigest $before[$i])
            $done++
        }
        Set-NisabaFile $record $newReceipt (Get-NisabaDigest $raw)
    } catch {
        while ($done -gt 0) {
            $done--
            Set-NisabaFile $files[$done] $before[$done] $digests[$done]
        }
        throw
    }
} finally {$owner.Dispose()}
$preview.status=if($remove){'removed'}elseif($rollback){'rolled_back'}elseif($upgrade){'upgraded'}else{'installed'}
$preview|ConvertTo-Json -Depth 5 -Compress
