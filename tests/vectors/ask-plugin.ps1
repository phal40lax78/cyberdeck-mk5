# tests/vectors/ask-plugin.ps1: native/vectors/ask-plugin.json.
# The plugin chatq-ask's hook commands and its version (native/SPEC.md 5.5.3):
# the real Get-ChatqAskHookPsLine, Get-ChatqAskHookCommand,
# Get-ChatqCheckpointHookCommand, Get-ChatqSaverHookCommand,
# Get-ChatqPluginWant, Get-ChatqAskPluginVersion and Write-ChatqAskPlugin of
# input.config and input.saver (the token saver's setting), under input.root as ChatRoot,
# input.data as the data folder and input.systemRoot as $env:SystemRoot (null:
# unset). input.native is the hooks' decision: false is PowerShell
# (CHATQ_ENGINE_HOOKS=ps), true is native at the binary input.exe, which the
# binary choice (Select-ChatqNativeBinary, pinned by the launch vectors) is
# stubbed to name. Read by native/crates/chatq-core/tests/ask_plugin_vectors.rs.
# -> {want {ask, checkpoint, saver, permits}, psLine, askCommand, checkpointCommand,
# checkpointCommandPs (the same under CHATQ_ENGINE_HOOKS=ps, which the native
# text is with chatqd checkpoint-hook put before the launcher), manualCommand (the -Manual block's
# question hook, whatever the decision), saverCommand, hash, files}:
# hash is the version after "<ChatVersion>-", which no machine's version
# moves; files is what the plugin's marketplace.json, plugin.json (at version
# 9.9.9) and hooks.json hold.

function New-NvAkPlCase {
    param([string]$Name, $Config = [ordered]@{}, [bool]$Native = $false, [string]$Root = 'C:\Users\me\Chat Agent', $Data = $null, $SystemRoot = 'C:\Windows', [bool]$Saver = $false, [string]$Exe = 'C:\Users\me\Chat Agent\bin\current\x86_64-pc-windows-msvc\chatqd.exe')
    if ($null -eq $Data) { $Data = $Root + '\data' }
    return [ordered]@{ name = $Name; input = [ordered]@{ config = $Config; saver = $Saver; root = $Root; data = $Data; systemRoot = $SystemRoot; native = $Native; exe = $Exe } }
}

Register-NvVector -Name 'ask-plugin' -About 'The plugin chatq-ask''s hook commands and version (src/ask.ps1): Get-ChatqAskHookPsLine, Get-ChatqAskHookCommand (the wrapper when input.native, with the binary choice stubbed to input.exe), Get-ChatqCheckpointHookCommand (chatqd checkpoint-hook before the launcher when input.native), Get-ChatqSaverHookCommand, Get-ChatqPluginWant, Get-ChatqAskPluginVersion and Write-ChatqAskPlugin of input.config and input.saver, with input.root as the root, input.data as the data folder and input.systemRoot as SystemRoot (null: unset). -> {want {ask, checkpoint, saver, permits}, psLine, askCommand, checkpointCommand, saverCommand, hash (the version after "<ChatVersion>-"), files}. Rust: chatq_core::askplugin' -Cases {
    $cp = [ordered]@{ usage = [ordered]@{ checkpoint = 90 } }
    New-NvAkPlCase 'powershell, an empty config'
    New-NvAkPlCase 'native, an empty config' -Native $true
    New-NvAkPlCase 'ask off' ([ordered]@{ ask = [ordered]@{ on = $false } })
    New-NvAkPlCase 'ask off, native' ([ordered]@{ ask = [ordered]@{ on = $false } }) -Native $true
    New-NvAkPlCase 'ask on in text' ([ordered]@{ ask = [ordered]@{ on = 'True' } })
    New-NvAkPlCase 'ask off in text' ([ordered]@{ ask = [ordered]@{ on = 'FALSE' } })
    New-NvAkPlCase 'ask off as a zero' ([ordered]@{ ask = [ordered]@{ on = 0 } })
    New-NvAkPlCase 'ask manual' ([ordered]@{ ask = [ordered]@{ manual = $true } })
    New-NvAkPlCase 'ask manual, native' ([ordered]@{ ask = [ordered]@{ manual = $true } }) -Native $true
    New-NvAkPlCase 'ask manual in text' ([ordered]@{ ask = [ordered]@{ manual = 'True' } })
    New-NvAkPlCase 'ask manual as a one' ([ordered]@{ ask = [ordered]@{ manual = 1 } })
    New-NvAkPlCase 'ask manual as a two is none' ([ordered]@{ ask = [ordered]@{ manual = 2 } })
    New-NvAkPlCase 'ask manual false' ([ordered]@{ ask = [ordered]@{ manual = $false } })
    New-NvAkPlCase 'ask manual in a list' ([ordered]@{ ask = [ordered]@{ manual = @($false, $true) } })
    New-NvAkPlCase 'ask manual in a list of one' ([ordered]@{ ask = [ordered]@{ manual = @($true) } })
    New-NvAkPlCase 'ask on in a list' ([ordered]@{ ask = [ordered]@{ on = @($false, $false) } })
    New-NvAkPlCase 'the checkpoint with ask on' $cp
    New-NvAkPlCase 'the checkpoint with ask on, native' $cp -Native $true
    New-NvAkPlCase 'the checkpoint alone, ask off' ([ordered]@{ ask = [ordered]@{ on = $false }; usage = [ordered]@{ checkpoint = 90 } })
    New-NvAkPlCase 'the checkpoint alone, ask manual, native' ([ordered]@{ ask = [ordered]@{ manual = $true }; usage = [ordered]@{ checkpoint = 75 } }) -Native $true
    New-NvAkPlCase 'another percent, the same text' ([ordered]@{ usage = [ordered]@{ checkpoint = 60 } })
    New-NvAkPlCase 'the checkpoint at 50' ([ordered]@{ usage = [ordered]@{ checkpoint = 50 } })
    New-NvAkPlCase 'the checkpoint at 99' ([ordered]@{ usage = [ordered]@{ checkpoint = 99 } })
    New-NvAkPlCase 'the checkpoint at 49 is off' ([ordered]@{ usage = [ordered]@{ checkpoint = 49 } })
    New-NvAkPlCase 'the checkpoint at 100 is off' ([ordered]@{ usage = [ordered]@{ checkpoint = 100 } })
    New-NvAkPlCase 'the checkpoint in text is off' ([ordered]@{ usage = [ordered]@{ checkpoint = '90' } })
    New-NvAkPlCase 'the checkpoint as a fraction is off' ([ordered]@{ usage = [ordered]@{ checkpoint = 90.5 } })
    New-NvAkPlCase 'the checkpoint off with ask off wants nothing' ([ordered]@{ ask = [ordered]@{ on = $false }; usage = [ordered]@{ checkpoint = 'off' } })
    New-NvAkPlCase 'the token saver with ask on' -Saver $true
    New-NvAkPlCase 'the token saver alone' ([ordered]@{ ask = [ordered]@{ on = $false } }) -Saver $true
    New-NvAkPlCase 'the token saver and the checkpoint, ask off' ([ordered]@{ ask = [ordered]@{ on = $false }; usage = [ordered]@{ checkpoint = 90 } }) -Saver $true
    New-NvAkPlCase 'all three, native' $cp -Saver $true -Native $true
    New-NvAkPlCase 'the token saver, a root with a trailing slash' -Saver $true -Root 'C:\Users\me\Chat Agent\'
    New-NvAkPlCase 'a root with a quote' -Root "C:\Users\it's me\Chat" -Native $true -Exe "C:\Users\it's me\Chat\bin\chatqd.exe"
    New-NvAkPlCase 'a root with a quote, powershell' $cp -Root "C:\Users\it's me\Chat"
    New-NvAkPlCase 'a data folder with a quote' $cp -Data "D:\it's\data"
    New-NvAkPlCase 'a root with a dollar' $cp -Root 'C:\Users\$me\Chat$Agent' -Native $true -Exe 'C:\Users\$me\Chat$Agent\bin\chatqd.exe'
    New-NvAkPlCase 'a root with a dollar, powershell' $cp -Root 'C:\Users\$me\Chat$Agent'
    New-NvAkPlCase 'a root with a trailing slash' $cp -Root 'C:\Users\me\Chat Agent\' -Native $true
    New-NvAkPlCase 'a root with forward slashes' $cp -Root 'C:/Users/me/Chat Agent' -Data 'C:/Users/me/Chat Agent/data' -Native $true -Exe 'C:/Users/me/Chat Agent/bin/chatqd.exe'
    $hangul = -join ([char]0xC0AC, [char]0xC6A9, [char]0xC790)
    New-NvAkPlCase 'a root in Hangul' $cp -Root "C:\$hangul\Chat" -Native $true -Exe "C:\$hangul\Chat\bin\chatqd.exe"
    New-NvAkPlCase 'no SystemRoot' $cp -SystemRoot $null
    New-NvAkPlCase 'an empty SystemRoot' $cp -SystemRoot ''
    New-NvAkPlCase 'a SystemRoot with a trailing backslash' $cp -SystemRoot 'C:\WINNT\'
    New-NvAkPlCase 'a SystemRoot on another drive' $cp -SystemRoot 'D:\Win dir'
    New-NvAkPlCase 'a binary with a space, the stable copy' -Native $true -Exe 'C:\Program Files\Chat\bin\current\x86_64-pc-windows-msvc\chatqd.exe'
    New-NvAkPlCase 'a binary with a quote' -Native $true -Exe "C:\a'b\chatqd.exe"
    New-NvAkPlCase 'a binary named by CHATQ_CHATQD in another place' $cp -Native $true -Exe 'E:\tools\chatqd.exe'
    # approvals in your own chats (native/SPEC.md 5.5.9): permit.chats, JSON
    # true alone once set and by default once a phone is paired, and a native
    # decision
    $pc = [ordered]@{ permit = [ordered]@{ chats = $true } }
    $pcOnly = [ordered]@{ ask = [ordered]@{ on = $false }; permit = [ordered]@{ chats = $true } }
    New-NvAkPlCase 'permits alone, native' $pcOnly -Native $true
    New-NvAkPlCase 'permits alone, powershell wants nothing' $pcOnly
    New-NvAkPlCase 'ask and permits, native' $pc -Native $true
    New-NvAkPlCase 'ask and permits, powershell has the question alone' $pc
    New-NvAkPlCase 'permits with ask manual, native' ([ordered]@{ ask = [ordered]@{ manual = $true }; permit = [ordered]@{ chats = $true } }) -Native $true
    New-NvAkPlCase 'permits for runs, permits for your chats not set, no phone' ([ordered]@{ permit = [ordered]@{ on = $true } }) -Native $true
    $pair = { param([bool]$On = $true) [ordered]@{ on = $On; topic = [ordered]@{ value = 'chatq-t'; protected = $false }; key = [ordered]@{ value = ('A' * 43); protected = $false } } }
    New-NvAkPlCase 'permits not set, a phone paired' ([ordered]@{ reply = (& $pair) }) -Native $true
    New-NvAkPlCase 'permits not set, a phone paired, powershell' ([ordered]@{ reply = (& $pair) })
    New-NvAkPlCase 'permits null, a phone paired' ([ordered]@{ reply = (& $pair); permit = [ordered]@{ chats = $null } }) -Native $true
    New-NvAkPlCase 'permits not set, a phone paired, replies off' ([ordered]@{ reply = (& $pair $false) }) -Native $true
    New-NvAkPlCase 'permits off, a phone paired' ([ordered]@{ reply = (& $pair); permit = [ordered]@{ chats = $false } }) -Native $true
    New-NvAkPlCase 'permits in text are off' ([ordered]@{ permit = [ordered]@{ chats = 'true' } }) -Native $true
    New-NvAkPlCase 'permits as a one are off' ([ordered]@{ permit = [ordered]@{ chats = 1 } }) -Native $true
    New-NvAkPlCase 'permits and the checkpoint, ask off, native' ([ordered]@{ ask = [ordered]@{ on = $false }; usage = [ordered]@{ checkpoint = 90 }; permit = [ordered]@{ chats = $true } }) -Native $true
    New-NvAkPlCase 'permits and the token saver, ask off, native' $pcOnly -Saver $true -Native $true
    New-NvAkPlCase 'all four, native' ([ordered]@{ usage = [ordered]@{ checkpoint = 90 }; permit = [ordered]@{ chats = $true } }) -Saver $true -Native $true
    New-NvAkPlCase 'permits, a root with a quote' $pc -Root "C:\Users\it's me\Chat" -Native $true -Exe "C:\Users\it's me\Chat\bin\chatqd.exe"
} -Expect {
    param($In, $Name)
    $aside = @{ Hooks = $env:CHATQ_ENGINE_HOOKS; Chatqd = $env:CHATQ_CHATQD; Sys = $env:SystemRoot; Root = $script:ChatRoot; Data = $script:ChatqData }
    # Join-Path wants the drive to be there, and a PC may have no D:. The
    # stand-in ends with this scope
    if (-not (Get-PSDrive -Name D -EA SilentlyContinue)) { $null = New-PSDrive -Name D -PSProvider FileSystem -Root ([System.IO.Path]::GetTempPath()) }
    try {
        if ($In.native) { $env:CHATQ_ENGINE_HOOKS = 'native'; $env:CHATQ_CHATQD = [string]$In.exe } else { $env:CHATQ_ENGINE_HOOKS = 'ps'; Remove-Item env:CHATQ_CHATQD -EA SilentlyContinue }
        [Environment]::SetEnvironmentVariable('SystemRoot', $(if ($null -eq $In.systemRoot) { $null } else { [string]$In.systemRoot }))
        $script:ChatRoot = [string]$In.root
        $script:ChatqData = [string]$In.data
        $nvExe = [string]$In.exe
        function Select-ChatqNativeBinary { param([string]$Ver, [switch]$NoStrike) @{ Exe = $nvExe; Why = ''; Struck = $false } }
        $cfg = $In.config
        $want = Get-ChatqPluginWant $cfg -Saver ([bool]$In.saver)
        $script:NvAkPlFiles = @()
        function Save-ChatqJson { param($Path, $Value) $script:NvAkPlFiles += , $Value }
        function New-ChatqDir { param($Path) }
        $null = Write-ChatqAskPlugin $want
        $v = Get-ChatqAskPluginVersion $want
        $pre = "$($script:ChatVersion)-"
        return [ordered]@{
            want = [ordered]@{ ask = [bool]$want.Ask; checkpoint = [bool]$want.Checkpoint; saver = [bool]$want.Saver; permits = [bool]$want.Permits }
            psLine = (Get-ChatqAskHookPsLine)
            askCommand = (Get-ChatqAskHookCommand)
            checkpointCommand = (Get-ChatqCheckpointHookCommand)
            checkpointCommandPs = $(if ($In.native) { $env:CHATQ_ENGINE_HOOKS = 'ps'; try { Get-ChatqCheckpointHookCommand } finally { $env:CHATQ_ENGINE_HOOKS = 'native' } } else { Get-ChatqCheckpointHookCommand })
            saverCommand = (Get-ChatqSaverHookCommand)
            manualCommand = (Get-ChatqAskHooksBlock @{ Ask = $true; Checkpoint = [bool]$want.Checkpoint; Any = $true } -Manual).PermissionRequest[0].hooks[0].command
            hash = $v.Substring($pre.Length)
            files = @($script:NvAkPlFiles | ForEach-Object { if ($_.Contains('version')) { $_.version = '9.9.9' }; $_ })
        }
    }
    finally {
        foreach ($p in @(@('CHATQ_ENGINE_HOOKS', 'Hooks'), @('CHATQ_CHATQD', 'Chatqd'), @('SystemRoot', 'Sys'))) { [Environment]::SetEnvironmentVariable($p[0], $aside[$p[1]]) }
        $script:ChatRoot = $aside.Root
        $script:ChatqData = $aside.Data
    }
}
