# tests/vectors/overlay-launch.ps1: native/vectors/overlay-launch.json, the
# overlay's launcher, as the Rust one ports it (native/overlay/collect:
# host/launch.rs). Five kinds of case:
# - exe: Get-ChatOverlayPanelExe over a root the case builds, the exe's path
#   under the root, or '';
# - handover: a loader with no version, or none: PowerShell goes on with the
#   version it has loaded, where the Rust launcher hands the start back to it;
# - args: Get-ChatOverlayRustArgs' line as words;
# - wait: Wait-ChatOverlayRustStart over a stand-in process, the lock and
#   host-starts.json: why the start is not good ('' where it is), and whether
#   the process was killed;
# - line: what Watch-ChatOverlayRustStart logs, its stamp cut off.

function New-NvOverlayLaunchRoot($In, [string]$Name) {
    # the case's root: its folder name, its files and folders, and its loader
    $root = Join-Path (Enter-NvData $Name) ([string]$In.root)
    [void][IO.Directory]::CreateDirectory($root)
    foreach ($d in @($In.dirs)) { if ($d) { [void][IO.Directory]::CreateDirectory([IO.Path]::Combine($root, [string]$d)) } }
    foreach ($f in @($In.files)) {
        if (-not $f) { continue }
        $p = [IO.Path]::Combine($root, [string]$f)
        [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($p))
        [IO.File]::WriteAllText($p, 'x')
    }
    if ($null -ne $In.loader) { [IO.File]::WriteAllText([IO.Path]::Combine($root, 'Chat-Session-Agent-Mk5.ps1'), [string]$In.loader) }
    return $root
}

function Get-NvOverlayLaunchExe($In, [string]$Name) {
    $was = @{ Root = $script:ChatRoot; Script = $script:ChatqScriptPath; Version = $script:ChatVersion }
    try {
        $root = (New-NvOverlayLaunchRoot $In $Name).Replace('/', '\')
        $script:ChatRoot = $root
        $script:ChatqScriptPath = Join-Path $root 'Chat-Session-Agent-Mk5.ps1'
        $script:ChatVersion = [string]$In.running
        $exe = Get-ChatOverlayPanelExe
        if ($exe) { return $exe.Substring($root.Length + 1).Replace('\', '/') }
        return ''
    }
    finally {
        $script:ChatRoot = $was.Root
        $script:ChatqScriptPath = $was.Script
        $script:ChatVersion = $was.Version
    }
}

function Get-NvOverlayLaunchWords($In) {
    $was = $script:ChatqData
    try {
        $script:ChatqData = [string]$In.data
        $line = Get-ChatOverlayRustArgs ([string]$In.open)
        # the only quoted word is the data folder, which holds no quote
        return , @([regex]::Matches($line, '"([^"]*)"|(\S+)') | ForEach-Object { if ($_.Groups[1].Success) { $_.Groups[1].Value } else { $_.Groups[2].Value } })
    }
    finally { $script:ChatqData = $was }
}

function New-NvOverlayLaunchProc($In) {
    # what Wait-ChatOverlayRustStart asks of a process
    $p = [pscustomobject]@{ HasExited = [bool]$In.exited; ExitCode = [int]$In.code; Id = 4242; Killed = $false }
    $p | Add-Member -MemberType ScriptMethod -Name Kill -Value { $this.Killed = $true }
    return $p
}

function Invoke-NvOverlayLaunchStart($In, [string]$Name, [switch]$Watch) {
    $null = Enter-NvData $Name
    $lock = $null
    try {
        if ($null -ne $In.starts) {
            $path = Get-ChatqNativeFile 'host-starts.json'
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
            [IO.File]::WriteAllText($path, [string]$In.starts)
        }
        if ($In.held) { $lock = [IO.File]::Open($script:ChatOverlayLockPath, 'OpenOrCreate', 'ReadWrite', 'None') }
        $proc = New-NvOverlayLaunchProc $In
        if (-not $Watch) {
            $why = Wait-ChatOverlayRustStart $proc -Ms ([int]$In.ms)
            return [ordered]@{ why = [string]$why; killed = [bool]$proc.Killed }
        }
        $was = $script:ChatOverlayRustWatchMs
        try {
            $script:ChatOverlayRustWatchMs = [int]$In.ms
            [void](Watch-ChatOverlayRustStart $proc)
        }
        finally { $script:ChatOverlayRustWatchMs = $was }
        $log = Join-Path $script:ChatqLogDir 'overlay.log'
        # one line: the stamp, two spaces, the words
        $text = [IO.File]::ReadAllText($log).TrimEnd("`r", "`n")
        return $text.Substring($text.IndexOf('  ', [StringComparison]::Ordinal) + 2)
    }
    finally { if ($lock) { $lock.Dispose() } }
}

Register-NvVector -Name 'overlay-launch' -About "The overlay's launcher: the exe of the loader's version (Get-ChatOverlayPanelExe), the host's words (Get-ChatOverlayRustArgs), the watch of a start (Wait-ChatOverlayRustStart) and the line a failed one logs (Watch-ChatOverlayRustStart). host/launch.rs ports them." -Cases {
    $leaf = 'x86_64-pc-windows-msvc/chatq-overlay.exe'
    $v = { param($ver) "`$script:ChatVersion = '$ver'`r`n" }
    $exe = { param($name, $root, $files, $dirs, $loader, $running, $kind = 'exe')
        [ordered]@{ name = $name; input = [ordered]@{ kind = $kind; root = $root; files = @($files); dirs = @($dirs); loader = $loader; running = $running } }
    }
    $mine = "bin/1.2.3/$leaf"
    & $exe "the version's exe" 'root' $mine @() (& $v '1.2.3') '1.2.3'
    & $exe "only another version's" 'root' "bin/1.2.2/$leaf" @() (& $v '1.2.3') '1.2.3'
    & $exe 'only bin/current' 'root' "bin/current/$leaf" @() (& $v '1.2.3') '1.2.3'
    & $exe "only a checkout's own build" 'root' 'native/overlay/target/release/chatq-overlay.exe' @() (& $v '1.2.3') '1.2.3'
    & $exe 'a folder of the exe name' 'root' @() $mine (& $v '1.2.3') '1.2.3'
    & $exe 'Hangul in the root' (U 'r\uD55C\uAE00') $mine @() (& $v '1.2.3') '1.2.3'
    & $exe 'a space and [1] in the root' 'ro ot [1]' $mine @() (& $v '1.2.3') '1.2.3'
    & $exe 'the loader newer than the one running' 'root' @($mine, "bin/1.3.0/$leaf") @() (& $v '1.3.0') '1.2.3'
    & $exe 'the loader older than the one running' 'root' @($mine, "bin/1.1.0/$leaf") @() (& $v '1.1.0') '1.2.3'
    & $exe 'a loader with no version line' 'root' $mine @() "# nothing here`r`n" '1.2.3' 'handover'
    & $exe 'no loader' 'root' $mine @() $null '1.2.3' 'handover'

    $words = { param($name, $data, $open) [ordered]@{ name = $name; input = [ordered]@{ kind = 'args'; data = $data; open = $open } } }
    & $words 'no console' 'C:\tool\data' ''
    & $words 'the console' 'C:\tool\data' 'console'
    & $words 'a space in the data folder' 'C:\my tool\data' 'console'
    & $words 'Hangul in the data folder' (U 'C:\\\uD55C\uAE00\\data') ''
    & $words 'a trailing backslash' 'C:\my tool\data\' 'console'

    $row = '{"pid":4242,"version":"x","at":0,"clean":false}'
    $start = { param($name, $exited, $code, $held, $starts, $ms = 10000, $kind = 'wait')
        [ordered]@{ name = $name; input = [ordered]@{ kind = $kind; exited = $exited; code = $code; held = $held; starts = $starts; ms = $ms } }
    }
    & $start 'the lock held' $false 0 $true $null
    & $start 'the lock held though it exited 3' $true 3 $true $null
    & $start 'exit 0' $true 0 $false $null
    & $start 'exit 3' $true 3 $false $null
    & $start 'a missing DLL' $true (-1073741515) $false $null
    & $start 'its pid in the starts' $true 7 $false "{`"starts`":[$row]}"
    & $start 'its pid as text' $true 7 $false '{"starts":[{"pid":"4242"}]}'
    & $start 'its pid among others' $true 7 $false "{`"starts`":[{`"pid`":1},$row,{`"pid`":9}]}"
    & $start 'one start, no list' $true 7 $false "{`"starts`":$row}"
    & $start "another's pid" $true 7 $false '{"starts":[{"pid":4243}]}'
    & $start 'starts not JSON' $true 7 $false '{not json'
    & $start 'a file with no starts' $true 7 $false '{"other":1}'
    & $start 'a bad row beside a good one' $true 7 $false "{`"starts`":[{`"pid`":`"x`",`"at`":`"y`"},$row]}"
    & $start 'no lock in 0.3 s' $false 0 $false $null 300
    & $start 'no lock in 1 s' $false 0 $false $null 1000

    & $start 'the line of an early exit' $true 3 $false $null 10000 'line'
    & $start 'the line of a timeout' $false 0 $false $null 300 'line'
} -Expect {
    param($In, $Name)
    switch ([string]$In.kind) {
        { $_ -in 'exe', 'handover' } { return (Get-NvOverlayLaunchExe $In $Name) }
        'args' { return , (Get-NvOverlayLaunchWords $In) }
        'wait' { return (Invoke-NvOverlayLaunchStart $In $Name) }
        'line' { return (Invoke-NvOverlayLaunchStart $In $Name -Watch) }
    }
}
