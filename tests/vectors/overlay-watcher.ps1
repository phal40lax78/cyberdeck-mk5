# tests/vectors/overlay-watcher.ps1: native/vectors/overlay-watcher.json,
# Test-ChatqLockHeld (src/shell.ps1) on watcher.lock in a data/ of the case's
# own (Enter-NvData), never the tool's. Test-ChatqWatcherAlive
# (src/alerts.ps1) asks the same file and must answer alike. Read by
# native/crates/chatq-core/tests/overlay_watcher_vectors.rs through
# chatq_core::fsx::lock_held.
#
# input.lock is what is at the path: none, a file, a directory, a file
# made and deleted again, or a symbolic link: to a file (symlink, the
# holder's handle opened through it), to a file deleted after
# (symlink-dangling) or to a directory (symlink-dir), its target
# watcher.target beside it. Where links cannot be made the case throws:
# its answer is never written. text is the file's, readOnly and hidden its
# attributes. holder is another handle on it through the call: none,
# exclusive (share None, as the watcher holds it), shared (share
# ReadWrite), or released (exclusive, then closed before the call).
# pidFile writes watcher.pid beside it, which the probe never reads.

Register-NvVector -Name 'overlay-watcher' -About 'Test-ChatqLockHeld (src/shell.ps1) on data/watcher.lock: {lock: none|file|directory|deleted|symlink|symlink-dangling|symlink-dir, text, readOnly, hidden, holder: none|exclusive|shared|released, pidFile} -> whether it is held. Test-ChatqWatcherAlive (src/alerts.ps1) answers the same.' -Cases {
    foreach ($c in @(
            @('no lock file', 'none', '', $false, $false, 'none', $false),
            @('an empty file, free', 'file', '', $false, $false, 'none', $false),
            @('a file with text, free', 'file', 'x', $false, $false, 'none', $false),
            @('free, a stale pid file', 'file', '', $false, $false, 'none', $true),
            @('held with no sharing', 'file', '', $false, $false, 'exclusive', $false),
            @('held with no sharing, the pid file there', 'file', '', $false, $false, 'exclusive', $true),
            @('held with sharing', 'file', '', $false, $false, 'shared', $false),
            @('the holder gone', 'file', '', $false, $false, 'released', $true),
            @('read-only', 'file', '', $true, $false, 'none', $false),
            @('hidden, free', 'file', '', $false, $true, 'none', $false),
            @('a directory named watcher.lock', 'directory', '', $false, $false, 'none', $false),
            @('deleted after being made', 'deleted', '', $false, $false, 'none', $false),
            @('a file symlink, its file free', 'symlink', '', $false, $false, 'none', $false),
            @('a file symlink, its file held', 'symlink', '', $false, $false, 'exclusive', $false),
            @('a file symlink, its file gone', 'symlink-dangling', '', $false, $false, 'none', $false),
            @('a directory symlink', 'symlink-dir', '', $false, $false, 'none', $false))) {
        [ordered]@{ name = $c[0]; input = [ordered]@{ lock = $c[1]; text = $c[2]; readOnly = $c[3]; hidden = $c[4]; holder = $c[5]; pidFile = $c[6] } }
    }
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    $p = $script:ChatqLockPath
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
    switch ([string]$In.lock) {
        'file' { [System.IO.File]::WriteAllText($p, [string]$In.text) }
        'directory' { $null = New-Item -ItemType Directory -Path $p }
        'deleted' { [System.IO.File]::WriteAllText($p, ''); [System.IO.File]::Delete($p) }
        { $_ -like 'symlink*' } {
            # Links are made as Rust's std makes them (CreateSymbolicLinkW with
            # ALLOW_UNPRIVILEGED_CREATE), so Developer Mode is enough under both
            # editions; 5.1's New-Item needs elevation and will not link to a
            # missing target. The dangling link is made, then its target deleted.
            if (-not ('NvLink.Native' -as [type])) {
                Add-Type -Namespace NvLink -Name Native -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("kernel32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode, SetLastError = true)]
[return: System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.I1)]
public static extern bool CreateSymbolicLinkW(string link, string target, uint flags);
'@
            }
            $k = $_
            $t = Join-Path (Split-Path -Parent $p) 'watcher.target'
            if ($k -eq 'symlink-dir') { $null = New-Item -ItemType Directory -Path $t }
            else { [System.IO.File]::WriteAllText($t, '') }
            # 0x2 is ALLOW_UNPRIVILEGED_CREATE, 0x1 is DIRECTORY
            $flags = if ($k -eq 'symlink-dir') { 0x3 } else { 0x2 }
            if (-not [NvLink.Native]::CreateSymbolicLinkW($p, $t, $flags)) {
                throw "cannot make a symbolic link here, so no answer: Win32 $([System.Runtime.InteropServices.Marshal]::GetLastWin32Error())"
            }
            if ($k -eq 'symlink-dangling') { [System.IO.File]::Delete($t) }
        }
    }
    if ($In.pidFile) { [System.IO.File]::WriteAllText($script:ChatqPidPath, "4242`r`n") }
    $holder = switch ([string]$In.holder) {
        'exclusive' { [System.IO.File]::Open($p, 'Open', 'ReadWrite', 'None') }
        'shared' { [System.IO.File]::Open($p, 'Open', 'ReadWrite', 'ReadWrite') }
        'released' { [System.IO.File]::Open($p, 'Open', 'ReadWrite', 'None').Dispose() }
    }
    if ($In.readOnly) { [System.IO.File]::SetAttributes($p, 'ReadOnly') }
    if ($In.hidden) { [System.IO.File]::SetAttributes($p, 'Hidden') }
    try {
        $held = Test-ChatqLockHeld $p
        if ((Test-ChatqWatcherAlive) -ne $held) { throw 'Test-ChatqWatcherAlive answers otherwise' }
    }
    finally {
        if ($holder) { $holder.Dispose() }
    }
    return $held
}
