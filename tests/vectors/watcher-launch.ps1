# tests/vectors/watcher-launch.ps1: native/vectors/watcher-launch.json
# (native/SPEC.md 2.7, 6.1). Get-ChatqWatcherLaunch's PowerShell branch
# (src/watcher.ps1): what chatqd must start when it starts the PowerShell
# watcher. Inputs stand in for what the function reads: psExe for
# (Get-Process -Id $PID).Path, script for $script:ChatqScriptPath (the -Path
# default, so no -Path is passed), logDir for $script:ChatqLogDir, and
# claude and codex for CHATQ_CLAUDE and CHATQ_CODEX in this process's
# environment, null for unset. antigravity, CHATQ_ANTIGRAVITY, is only in the
# cases that set it (the older answers have no such key): a case without it
# runs with it unset, whatever this process's own is. copilotcli,
# CHATQ_COPILOTCLI, the same. Read by
# native/crates/chatq-core/tests/watcher_launch_vectors.rs.

function Set-NvWatcherLaunchEnv([string]$Name, $Value) {
    # $null removes it: on pwsh 7 SetEnvironmentVariable(name, $null) would
    # set it empty, as PowerShell passes $null to a string as ''
    if ($null -eq $Value) { Remove-Item -LiteralPath "env:$Name" -EA SilentlyContinue }
    else { [Environment]::SetEnvironmentVariable($Name, [string]$Value) }
}

# the outbox sender's launch, under the variables the case sets and no others
function Get-NvOutboxLaunch($In) {
    # SystemRoot is set too: the sender's exe is under it, spelled per machine
    $names = 'CLAUDE_CONFIG_DIR', 'CODEX_HOME', 'CHATQ_CLAUDE', 'CHATQ_CODEX', 'CHATQ_GH', 'SystemRoot'
    $wasLog = $script:ChatqLogDir
    $wasEnv = @{}
    foreach ($n in $names) { $wasEnv[$n] = [Environment]::GetEnvironmentVariable($n) }
    try {
        $script:ChatqLogDir = [string]$In.logDir
        foreach ($n in $names) { Set-NvWatcherLaunchEnv $n $(if ($n -eq 'SystemRoot') { 'C:\Windows' } elseif (Get-NvHas $In.env $n) { $In.env.$n } else { $null }) }
        $r = Get-ChatqOutboxLaunch -Path ([string]$In.script)
    }
    finally {
        $script:ChatqLogDir = $wasLog
        foreach ($n in $names) { Set-NvWatcherLaunchEnv $n $wasEnv[$n] }
    }
    return [ordered]@{ exe = $r.Exe; args = @($r.Args); command = $r.Command }
}

Register-NvVector -Name 'watcher-launch' -About 'The cases with outbox: true are Get-ChatqOutboxLaunch (src/phone.ps1) instead, {script, logDir, env} -> {exe, args, command}, env the variables that go along; only pwsh begins the command with the PSModulePath of Windows PowerShell. The rest: Get-ChatqWatcherLaunch (src/watcher.ps1), PowerShell branch: {psExe, script, logDir, claude, codex, and antigravity and copilotcli when the case has them} -> {exe, args, command}; args end with -EncodedCommand base64(UTF-16LE(command)). claude, codex, antigravity and copilotcli are CHATQ_CLAUDE, CHATQ_CODEX, CHATQ_ANTIGRAVITY and CHATQ_COPILOTCLI, null for unset, the last two absent when unset; the log file is Join-Path logDir watcher.log, as Windows PowerShell joins' -Cases {
    $ps51 = 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe'
    $ps7 = 'C:\Program Files\PowerShell\7\pwsh.exe'
    $script = 'C:\tools\chatq\Chat-Session-Agent-Mk5.ps1'
    $logs = 'C:\tools\chatq\data\logs'
    $cases = @(
        @('plain', $ps51, $script, $logs, $null, $null),
        @('pwsh 7', $ps7, $script, $logs, $null, $null),
        @('claude set', $ps51, $script, $logs, 'C:\npm\claude.cmd', $null),
        @('codex set', $ps51, $script, $logs, $null, 'C:\npm\codex.cmd'),
        @('both set', $ps7, $script, $logs, 'C:\npm\claude.cmd', 'C:\npm\codex.cmd'),
        @('single quotes', $ps51, "C:\it's\chat.ps1", "C:\it's\data\logs", "C:\it's\claude.cmd", "it''s"),
        @('curly single quotes', $ps51, (U 'C:\\a\u2018b\u2019c\\chat.ps1'), (U 'C:\\a\u201ab\u201bc\\logs'), (U '\u2018\u2019\u201a\u201b'), (U 'x\u2019''')),
        @('double and prime quotes', $ps51, (U 'C:\\a\u201cb\u201d\\chat.ps1'), 'C:\a"b\logs', (U 'c\u2032d'), 'say "hi"'),
        @('dollar and backtick', $ps7, 'C:\$env:x\`a\chat.ps1', 'C:\$(boom)\logs', '$env:USERNAME', 'a`b`$c'),
        @('spaces', $ps7, 'C:\my tools\chat q\Chat Session Agent Mk5.ps1', 'C:\my tools\chat q\data\logs', 'C:\Program Files\nodejs\claude.cmd', $null),
        @('hangul', $ps51, (U 'C:\\\uc0ac\uc6a9\uc790\\chatq\\Chat-Session-Agent-Mk5.ps1'), (U 'C:\\\uc0ac\uc6a9\uc790\\chatq\\data\\logs'), (U 'C:\\\ud55c\\claude.cmd'), $null),
        @('astral', $ps7, (U 'C:\\\ud83d\ude00\\chat.ps1'), (U 'C:\\\ud83d\ude00\\data\\logs'), $null, (U '\ud83d\ude00')),
        @('newline in a value', $ps51, $script, $logs, "C:\a`nb\claude.cmd", $null),
        @('relative paths', $ps51, '.\Chat-Session-Agent-Mk5.ps1', 'data\logs', $null, $null),
        @('forward slashes', $ps7, 'C:/tools/chatq/Chat-Session-Agent-Mk5.ps1', 'C:/tools/chatq/data/logs', 'C:/npm/claude.cmd', $null),
        @('relative forward slashes', $ps51, 'chatq/chat.ps1', 'data/logs', $null, $null),
        @('trailing backslash', $ps51, $script, 'C:\tools\chatq\data\logs\', $null, $null),
        @('trailing forward slash', $ps51, $script, 'data\logs/', $null, $null),
        @('two trailing backslashes', $ps51, $script, 'C:\a\data\logs\\', $null, $null),
        @('trailing backslash and slash', $ps7, $script, 'C:\a\data\logs\/', $null, $null),
        @('doubled slash inside', $ps51, $script, 'C:\a//b\logs', $null, $null),
        @('drive alone', $ps51, $script, 'C:', $null, $null),
        @('drive root', $ps51, $script, 'C:\', $null, $null),
        @('drive root forward', $ps7, $script, 'C:/', $null, $null),
        @('trailing space', $ps51, $script, 'C:\a\data\logs ', $null, $null),
        @('wildcards', $ps7, 'C:\a\[x]\*.ps1', 'C:\a\[x]\*\logs', $null, $null),
        @('dot segments', $ps51, 'C:\a\.\b\..\chat.ps1', 'C:\a\.\b\..\logs', $null, $null),
        @('unc', $ps51, '\\server\share\chatq\chat.ps1', '\\server\share\chatq\data\logs', $null, $null),
        @('exe with quotes', "C:\it's\pwsh.exe", $script, $logs, $null, $null),
        @('antigravity set', $ps51, $script, $logs, $null, $null, 'C:\Users\a\.gemini\bin\agy.cmd'),
        @('antigravity set, pwsh 7', $ps7, $script, $logs, $null, $null, 'C:\Users\a\.gemini\bin\agy.exe'),
        @('all three set', $ps7, $script, $logs, 'C:\npm\claude.cmd', 'C:\npm\codex.cmd', 'C:\npm\agy.cmd'),
        @('antigravity empty is none', $ps51, $script, $logs, $null, $null, ''),
        @('antigravity, single quotes', $ps51, $script, $logs, $null, $null, "C:\it's\agy.cmd"),
        @('antigravity, dollar and backtick', $ps7, $script, $logs, $null, $null, 'C:\$env:x\`a\agy.cmd'),
        @('antigravity, hangul', $ps51, $script, $logs, $null, $null, (U 'C:\\\ud55c\\agy.cmd')),
        @('antigravity, spaces and a newline', $ps51, $script, $logs, $null, $null, "C:\my tools\a`nb\agy.cmd"),
        @('copilotcli set', $ps51, $script, $logs, $null, $null, $null, 'C:\npm\copilot.cmd'),
        @('all four set', $ps7, $script, $logs, 'C:\npm\claude.cmd', 'C:\npm\codex.cmd', 'C:\npm\agy.cmd', 'C:\npm\copilot.cmd'),
        @('copilotcli empty is none', $ps51, $script, $logs, $null, $null, $null, ''),
        @('copilotcli, single quotes', $ps7, $script, $logs, $null, $null, $null, "C:\it's\copilot.cmd")
    )
    foreach ($c in $cases) {
        $wlIn = [ordered]@{ psExe = $c[1]; script = $c[2]; logDir = $c[3]; claude = $c[4]; codex = $c[5] }
        if ($c.Count -gt 6 -and $null -ne $c[6]) { $wlIn['antigravity'] = $c[6] }
        if ($c.Count -gt 7) { $wlIn['copilotcli'] = $c[7] }
        [ordered]@{ name = $c[0]; input = $wlIn }
    }
    $sender = @(
        @('outbox sender', $script, $logs, [ordered]@{}),
        @('outbox sender, everything carried', $script, $logs, [ordered]@{ CLAUDE_CONFIG_DIR = 'D:\claude'; CODEX_HOME = 'D:\codex'; CHATQ_CLAUDE = 'C:\npm\claude.cmd'; CHATQ_CODEX = 'C:\npm\codex.cmd'; CHATQ_GH = 'C:\gh\gh.exe' }),
        @('outbox sender, quotes and hangul', "C:\it's\chat.ps1", (U 'C:\\\uc0ac\\data\\logs'), [ordered]@{ CODEX_HOME = "C:\it's\codex" })
    )
    foreach ($c in $sender) {
        [ordered]@{ name = $c[0]; input = [ordered]@{ outbox = $true; psExe = $ps51; script = $c[1]; logDir = $c[2]; env = $c[3] } }
    }
} -Expect {
    param($In, $Name)
    if (Get-NvHas $In 'outbox') { return Get-NvOutboxLaunch $In }
    $wlExe = [string]$In.psExe
    $wasScript = $script:ChatqScriptPath
    $wasLog = $script:ChatqLogDir
    $wasEnv = @{}
    foreach ($n in 'CHATQ_CLAUDE', 'CHATQ_CODEX', 'CHATQ_ANTIGRAVITY', 'CHATQ_COPILOTCLI') { $wasEnv[$n] = [Environment]::GetEnvironmentVariable($n) }
    # this block's own, so it goes with it: the launcher's process
    function Get-Process { param($Id) [pscustomobject]@{ Path = $wlExe } }
    try {
        $script:ChatqScriptPath = [string]$In.script
        $script:ChatqLogDir = [string]$In.logDir
        Set-NvWatcherLaunchEnv 'CHATQ_CLAUDE' $In.claude
        Set-NvWatcherLaunchEnv 'CHATQ_CODEX' $In.codex
        Set-NvWatcherLaunchEnv 'CHATQ_ANTIGRAVITY' $(if (Get-NvHas $In 'antigravity') { $In.antigravity } else { $null })
        Set-NvWatcherLaunchEnv 'CHATQ_COPILOTCLI' $(if (Get-NvHas $In 'copilotcli') { $In.copilotcli } else { $null })
        $r = Get-ChatqWatcherLaunch
    }
    finally {
        $script:ChatqScriptPath = $wasScript
        $script:ChatqLogDir = $wasLog
        foreach ($n in 'CHATQ_CLAUDE', 'CHATQ_CODEX', 'CHATQ_ANTIGRAVITY', 'CHATQ_COPILOTCLI') { Set-NvWatcherLaunchEnv $n $wasEnv[$n] }
    }
    $argv = @($r.Args)
    if ($r.Engine -ne 'ps') { throw "the $($r.Engine) branch" }
    if ([Text.Encoding]::Unicode.GetString([Convert]::FromBase64String([string]$argv[-1])) -cne $r.Command) { throw '-EncodedCommand is not the command' }
    return [ordered]@{ exe = $r.Exe; args = $argv; command = $r.Command }
}
