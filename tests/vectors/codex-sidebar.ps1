# tests/vectors/codex-sidebar.ps1: native/vectors/codex-sidebar.json, the
# process half of the Codex sidebar test (Test-ChatCodexSidebarProc,
# src/codex-appserver.ps1) that codex_sidebar_of
# (native/crates/chatq-core/src/live/procs.rs) answers the same. Input
# {processes}: [{pid, parent, name}], the names as the table is read, with or
# without .exe. Answer {sidebar}: a process named codex whose parent is
# named Code or Code - Insiders runs (names case-blind, one .exe cut). Read by
# native/crates/chatq-core/tests/codex_sidebar_vectors.rs.

Register-NvVector -Name 'codex-sidebar' -About 'Test-ChatCodexSidebarProc (src/codex-appserver.ps1): whether an extension''s Codex app-server runs, from the process list: {processes: [{pid, parent, name}]} -> {sidebar}' -Cases {
    $p = { param($Id, $Parent, $Name) [ordered]@{ pid = $Id; parent = $Parent; name = $Name } }
    foreach ($c in @(
            @('codex under Code', @((& $p 10 1 'Code.exe'), (& $p 11 10 'codex.exe'))),
            @('codex under Code - Insiders', @((& $p 10 1 'Code - Insiders.exe'), (& $p 11 10 'codex.exe'))),
            @('names in other case', @((& $p 10 1 'CODE.EXE'), (& $p 11 10 'Codex.Exe'))),
            @('names with no .exe', @((& $p 10 1 'Code'), (& $p 11 10 'codex'))),
            @('a terminal''s codex', @((& $p 10 1 'WindowsTerminal.exe'), (& $p 11 10 'pwsh.exe'), (& $p 12 11 'codex.exe'))),
            @('codex under a codex', @((& $p 10 1 'codex.exe'), (& $p 11 10 'codex.exe'))),
            @('a codex.cmd is no codex', @((& $p 10 1 'Code.exe'), (& $p 11 10 'codex.cmd'))),
            @('a longer name is no codex', @((& $p 10 1 'Code.exe'), (& $p 11 10 'codex-helper.exe'))),
            @('a longer name is no Code', @((& $p 10 1 'Code Helper.exe'), (& $p 11 10 'codex.exe'))),
            @('a grandchild of Code', @((& $p 10 1 'Code.exe'), (& $p 11 10 'node.exe'), (& $p 12 11 'codex.exe'))),
            @('a parent that is not listed', @((& $p 11 99 'codex.exe'))),
            @('one of several', @((& $p 10 1 'Code.exe'), (& $p 11 10 'node.exe'), (& $p 12 1 'pwsh.exe'), (& $p 13 12 'codex.exe'), (& $p 14 10 'codex.exe'))),
            @('a codex with no parent pid', @((& $p 11 0 'codex.exe'))),
            @('no processes', @())
        )) {
        [ordered]@{ name = $c[0]; input = [ordered]@{ processes = @($c[1]) } }
    }
} -Expect {
    param($In, $Name)
    $t = @{}
    foreach ($q in @($In.processes)) { $t[[int]$q.pid] = @{ Pid = [int]$q.pid; Parent = [int]$q.parent; Name = [string]$q.name; Start = $null } }
    return [ordered]@{ sidebar = [bool](Test-ChatCodexSidebarProc $t) }
}
