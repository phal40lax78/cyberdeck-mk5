# tests/vectors/overlay-code.ps1: native/vectors/overlay-code.json, how the
# chip's open finds VS Code and starts it, as src/live-chats.ps1 does and as
# the Rust overlay ports it (native/overlay/collect/src/code.rs). Kinds:
# - drops: the variable names a child that starts code must not inherit
#   (Get-ChatCodeEnvDrops), in the order given;
# - launch: code and folder, Windows or not, the ComSpec - the exe and the
#   argument line (Get-ChatCodeLaunch), null where the path cannot go on a
#   command line;
# - find: CHATQ_CODE, the running Code.exe files, PATH, PATHEXT,
#   LOCALAPPDATA and ProgramFiles, over the files made - the command found
#   (Find-ChatCodeCommand), null where none is. Windows PowerShell 5.1's
#   Get-Command is the one the Rust port follows.
# A find case's files are under its data/ (Enter-NvData); {D} in an input is
# that folder, <D> in an answer, slashes forward. `files` are relative to it.
# Open-ChatCodeWindow itself runs a process, and so is a Rust unit test
# (code.rs).

function Get-NvCodeNorm($V, [string]$Dir) {
    # a path with the case's folder as <D>, slashes forward
    if ($null -eq $V) { return $null }
    $s = [string]$V
    if ($s.StartsWith($Dir, [StringComparison]::OrdinalIgnoreCase)) { $s = '<D>' + $s.Substring($Dir.Length) }
    return $s.Replace('\', '/')
}

function Invoke-NvCodeWithEnv([hashtable]$Vars, [scriptblock]$Body) {
    # $Body with these process variables set (an empty one is unset), then
    # put back
    $was = @{}
    foreach ($k in @($Vars.Keys)) { $was[$k] = [Environment]::GetEnvironmentVariable($k, 'Process') }
    try {
        foreach ($k in @($Vars.Keys)) {
            $v = [string]$Vars[$k]
            [Environment]::SetEnvironmentVariable($k, $(if ($v) { $v } else { $null }), 'Process')
        }
        & $Body
    }
    finally {
        foreach ($k in @($was.Keys)) { [Environment]::SetEnvironmentVariable($k, $was[$k], 'Process') }
    }
}

$script:NvCodeExt = '.COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC'

Register-NvVector -Name 'overlay-code' -About "how the chip's open finds VS Code and starts it: the variables a child that starts code drops (Get-ChatCodeEnvDrops), the exe and arguments of code -n <folder> (Get-ChatCodeLaunch), and the code command found from CHATQ_CODE, the running Code.exe files, PATH and PATHEXT, and the installers' places (Find-ChatCodeCommand) - Windows PowerShell 5.1's Get-Command" -Cases {
    # --- drops ---------------------------------------------------------------------
    $D = { param($name, $names) [ordered]@{ name = "drops: $name"; input = [ordered]@{ kind = 'drops'; names = @($names) } } }
    & $D 'the session variables of VS Code and Electron, the rest kept' @('PATH', 'CLAUDE_CONFIG_DIR', 'VSCODE_PID', 'vscode_cwd', 'ELECTRON_RUN_AS_NODE', 'electron_no_attach_console')
    & $D 'none' @()
    & $D 'one, kept' @('VSCODE_PID')
    & $D 'one, not' @('PATH')
    & $D 'the prefix alone' @('VSCODE_', 'ELECTRON_')
    & $D 'no underscore' @('VSCODE', 'ELECTRON', 'VSCODEX_A')
    & $D 'a prefix only at the start' @('XVSCODE_A', 'MY_ELECTRON_B', 'VSCODE_C')
    & $D 'mixed case' @('Vscode_Pid', 'ElEcTrOn_x', 'Vscode', 'electron')
    & $D 'order and duplicates kept' @('ELECTRON_B', 'x', 'VSCODE_A', 'ELECTRON_B')
    & $D 'a line break after the prefix' @("VSCODE_A`nB", "A`nVSCODE_B")
    & $D 'an empty name' @('', 'VSCODE_X')
    # --- launch --------------------------------------------------------------------
    $L = { param($name, $code, $folder, $win = $true, $comspec = 'C:\Windows\System32\cmd.exe') [ordered]@{ name = "launch: $name"; input = [ordered]@{ kind = 'launch'; code = $code; folder = $folder; windows = $win; comspec = $comspec } } }
    & $L 'code.cmd through cmd, an & kept' 'C:\VS Code\bin\code.cmd' 'D:\a & b'
    & $L 'code.cmd, a plain folder' 'C:\VS Code\bin\code.cmd' 'D:\proj'
    & $L 'no ComSpec: cmd.exe' 'C:\VS Code\bin\code.cmd' 'D:\proj' $true ''
    & $L 'another ComSpec' 'C:\VS Code\bin\code.cmd' 'D:\proj' $true 'D:\sh\cmd2.exe'
    & $L 'code.cmd, a folder with ^ | ( ) ! kept' 'C:\bin\code.cmd' 'D:\a^b|c(d)!e'
    & $L 'a folder ending in a backslash gets a dot' 'C:\bin\code.cmd' 'D:\a b\'
    & $L 'a drive root gets a dot' 'C:\bin\code.cmd' 'D:\'
    & $L 'two trailing backslashes: one dot' 'C:\bin\code.cmd' 'D:\a\\'
    & $L 'a % in the folder: refused' 'C:\bin\code.cmd' 'D:\100%'
    & $L 'two % in the folder: refused' 'C:\bin\code.cmd' 'D:\%TEMP%\x'
    & $L 'a % in the code: refused' 'C:\100%\bin\code.cmd' 'D:\proj'
    & $L 'a quote in the folder: refused' 'C:\bin\code.cmd' 'D:\a"b'
    & $L 'a quote in the code: refused' 'C:\"bin\code.cmd' 'D:\proj'
    & $L 'a line feed in the folder: refused' 'C:\bin\code.cmd' "D:\a`nb"
    & $L 'a carriage return in the folder: refused' 'C:\bin\code.cmd' "D:\a`rb"
    & $L 'a Hangul folder' 'C:\bin\code.cmd' ('D:\' + [char]0xD55C + [char]0xAE00)
    & $L 'an .exe, started itself with -n' 'C:\VS Code\Code.exe' 'D:\a b'
    & $L 'an .exe, a plain folder: no quotes' 'C:\VSCode\Code.exe' 'D:\proj'
    & $L 'an .EXE in capitals' 'C:\VS Code\CODE.EXE' 'D:\a b'
    & $L 'an .Exe in any case' 'C:\VS Code\Code.Exe' 'D:\proj'
    & $L 'an .exe, a quote in the folder: escaped, not refused' 'C:\VS Code\Code.exe' 'D:\a"b'
    & $L 'an .exe, a % in the folder: kept' 'C:\VS Code\Code.exe' 'D:\100%'
    & $L 'an .exe, a trailing backslash: no dot' 'C:\VS Code\Code.exe' 'D:\a b\'
    & $L 'an .exe, a trailing backslash with no space' 'C:\VS Code\Code.exe' 'D:\a\'
    & $L 'an .exe and a final line feed: $ matches before it' "C:\VS Code\Code.exe`n" 'D:\proj'
    & $L 'an .exe and a final carriage return: not an .exe' "C:\VS Code\Code.exe`r" 'D:\proj'
    & $L 'a .cmd named like an .exe in the middle' 'C:\x.exe\bin\code.cmd' 'D:\proj'
    & $L 'not Windows: the code started itself' '/usr/bin/code' '/home/me/a b' $false ''
    & $L 'not Windows, a .cmd: still itself' 'C:\bin\code.cmd' 'D:\100%' $false ''
    & $L 'no code' '' 'D:\proj'
    & $L 'no folder' 'C:\bin\code.cmd' ''
    & $L 'neither' '' ''
    & $L 'no code, not Windows' '' '/x' $false ''
    # --- find ----------------------------------------------------------------------
    $F = {
        param($name, $files, [hashtable]$o = @{})
        $get = { param($k, $d) if ($o.ContainsKey($k)) { $o[$k] } else { $d } }
        [ordered]@{ name = "find: $name"; input = [ordered]@{
                kind = 'find'; files = @($files)
                chatqCode = (& $get 'code' ''); running = @(& $get 'running' @()); path = (& $get 'path' '')
                pathext = (& $get 'ext' $script:NvCodeExt); localAppData = (& $get 'la' ''); programFiles = (& $get 'pf' '')
            } }
    }
    $laCmd = 'la\Programs\Microsoft VS Code\bin\code.cmd'
    $pfCmd = 'pf\Microsoft VS Code\bin\code.cmd'
    & $F 'nothing anywhere' @()
    & $F 'CHATQ_CODE as it is, found or not' @() @{ code = 'C:\no\such\code.cmd' }
    & $F 'CHATQ_CODE wins over every other leg' @('run\bin\code.cmd', 'p1\code.cmd', $laCmd, $pfCmd) @{ code = 'C:\mine\code.exe'; running = @('{D}\run\Code.exe'); path = '{D}\p1'; la = '{D}\la'; pf = '{D}\pf' }
    & $F 'running: the code.cmd beside the Code.exe' @('run\bin\code.cmd') @{ running = @('{D}\run\Code.exe') }
    & $F 'running: code-insiders.cmd when it is the one there' @('run\bin\code-insiders.cmd') @{ running = @('{D}\run\Code - Insiders.exe') }
    & $F 'running: code.cmd before code-insiders.cmd' @('run\bin\code-insiders.cmd', 'run\bin\code.cmd') @{ running = @('{D}\run\Code.exe') }
    & $F 'running: a Code.exe with no bin passed over, the next one used' @('b\bin\code.cmd') @{ running = @('{D}\a\Code.exe', '{D}\b\Code.exe') }
    & $F 'running: none with a bin: the later legs' @('pf\Microsoft VS Code\bin\code.cmd') @{ running = @('{D}\a\Code.exe'); pf = '{D}\pf' }
    & $F 'running before PATH, local and system' @('run\bin\code.cmd', 'p1\code.cmd', $laCmd, $pfCmd) @{ running = @('{D}\run\Code.exe'); path = '{D}\p1'; la = '{D}\la'; pf = '{D}\pf' }
    & $F 'PATH: code.cmd in one folder' @('p1\code.cmd') @{ path = '{D}\p1' }
    & $F 'PATH: the first folder with one wins' @('p1\code.cmd', 'p2\code.cmd') @{ path = '{D}\p2;{D}\p1' }
    & $F 'PATH: a folder with both code and code.cmd gives code.cmd' @('p1\code', 'p1\code.cmd') @{ path = '{D}\p1' }
    & $F 'PATH: only the extension-less code' @('p1\code') @{ path = '{D}\p1' }
    & $F 'PATH: an earlier folder with the bare code beats a later code.cmd' @('p1\code', 'p2\code.cmd') @{ path = '{D}\p1;{D}\p2' }
    & $F 'PATH: an earlier code.cmd beats a later bare code' @('p1\code.cmd', 'p2\code') @{ path = '{D}\p1;{D}\p2' }
    & $F 'PATH: code.exe before code.cmd by the default PATHEXT' @('p1\code.exe', 'p1\code.cmd') @{ path = '{D}\p1' }
    & $F 'PATH: code.cmd before code.exe by PATHEXT .CMD;.EXE' @('p1\code.exe', 'p1\code.cmd') @{ path = '{D}\p1'; ext = '.CMD;.EXE' }
    & $F 'PATH: code.bat before code.cmd by the default PATHEXT' @('p1\code.bat', 'p1\code.cmd') @{ path = '{D}\p1' }
    & $F 'PATH: code.cmd and code.exe, then the bare code, by PATHEXT .EXE;.CMD' @('p1\code', 'p1\code.cmd', 'p1\code.exe') @{ path = '{D}\p1'; ext = '.EXE;.CMD' }
    & $F 'PATH: an extension PATHEXT does not list is not found' @('p1\code.exe') @{ path = '{D}\p1'; ext = '.CMD' }
    & $F 'PATH: an empty PATHEXT finds the bare code only' @('p1\code.cmd', 'p2\code') @{ path = '{D}\p1;{D}\p2'; ext = '' }
    & $F 'PATH: PATHEXT with empty entries' @('p1\code.cmd') @{ path = '{D}\p1'; ext = ';;.CMD;;' }
    & $F 'PATH: PATHEXT entries are not trimmed' @('p1\code.cmd') @{ path = '{D}\p1'; ext = ' .CMD ' }
    & $F 'PATH: a PATHEXT entry with no dot is not an extension' @('p1\code.cmd') @{ path = '{D}\p1'; ext = 'CMD' }
    & $F 'PATH: PATHEXT in lower case' @('p1\code.cmd') @{ path = '{D}\p1'; ext = '.cmd' }
    & $F 'PATH: the file as it is named on disk' @('p1\Code.CMD') @{ path = '{D}\p1' }
    & $F 'PATH: an upper-case CODE.EXE' @('p1\CODE.EXE') @{ path = '{D}\p1' }
    & $F 'PATH: a script PATHEXT lists is found too' @('p1\code.js') @{ path = '{D}\p1' }
    & $F 'PATH: a longer name is not code' @('p1\code.cmd.bak', 'p1\code-insiders.cmd', 'p1\codex.cmd') @{ path = '{D}\p1' }
    & $F 'PATH: an empty entry passed over' @('p1\code.cmd') @{ path = ';{D}\p1' }
    & $F 'PATH: empty entries between' @('p1\code.cmd') @{ path = '{D}\nope;;{D}\p1;' }
    & $F 'PATH: a folder that is not there' @('p1\code.cmd') @{ path = '{D}\missing;{D}\p1' }
    & $F 'PATH: a quoted entry is found nowhere' @('p1\code.cmd') @{ path = '"{D}\p1"' }
    & $F 'PATH: a quoted entry, then a plain one' @('p1\code.cmd', 'p2\code.cmd') @{ path = '"{D}\p1";{D}\p2' }
    & $F 'PATH: a trailing backslash on the entry' @('p1\code.cmd') @{ path = '{D}\p1\' }
    & $F 'PATH: empty' @('p1\code.cmd') @{ path = '' }
    & $F 'PATH before the installers' @('p1\code.cmd', $laCmd, $pfCmd) @{ path = '{D}\p1'; la = '{D}\la'; pf = '{D}\pf' }
    & $F 'local: the per-user install' @($laCmd) @{ la = '{D}\la' }
    & $F 'local before system' @($laCmd, $pfCmd) @{ la = '{D}\la'; pf = '{D}\pf' }
    & $F 'local: not there, then system' @($pfCmd) @{ la = '{D}\la'; pf = '{D}\pf' }
    & $F 'local: a trailing backslash on the folder' @($laCmd) @{ la = '{D}\la\' }
    & $F 'system: the machine install' @($pfCmd) @{ pf = '{D}\pf' }
    & $F 'system: a LOCALAPPDATA with no install' @($pfCmd) @{ la = '{D}\other'; pf = '{D}\pf' }
    & $F 'neither installer there' @() @{ la = '{D}\la'; pf = '{D}\pf' }
}  -Expect {
    param($In, $Name)
    switch ([string]$In.kind) {
        'drops' { return , @(Get-ChatCodeEnvDrops ([string[]]@($In.names))) }
        'launch' {
            $r = Invoke-NvCodeWithEnv @{ ComSpec = [string]$In.comspec } { Get-ChatCodeLaunch ([string]$In.code) ([string]$In.folder) ([bool]$In.windows) }
            if ($null -eq $r) { return $null }
            return [ordered]@{ exe = [string]$r.Exe; args = [string]$r.Arguments }
        }
        'find' {
            $dir = Enter-NvData $Name
            foreach ($f in @($In.files)) {
                $p = Join-Path $dir ([string]$f)
                $null = New-Item -ItemType Directory -Path (Split-Path $p -Parent) -Force
                [IO.File]::WriteAllText($p, 'x')
            }
            $fill = { param($s) ([string]$s).Replace('{D}', $dir) }
            $vars = @{
                CHATQ_CODE = (& $fill $In.chatqCode); PATH = (& $fill $In.path); PATHEXT = (& $fill $In.pathext)
                LOCALAPPDATA = (& $fill $In.localAppData); ProgramFiles = (& $fill $In.programFiles)
            }
            $exes = @(foreach ($e in @($In.running)) { & $fill $e })
            $wasSeam = $script:ChatCodeExesSeam
            $script:ChatCodeExesSeam = { @($exes) }.GetNewClosure()
            try { $got = Invoke-NvCodeWithEnv $vars { Find-ChatCodeCommand } }
            finally { $script:ChatCodeExesSeam = $wasSeam }
            return (Get-NvCodeNorm $got $dir)
        }
        default { throw "no kind '$($In.kind)'" }
    }
}
