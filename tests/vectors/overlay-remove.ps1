# tests/vectors/overlay-remove.ps1: the panel's delete and archive, as the Rust
# host does them itself (native/overlay/collect/src/remove/). The generator
# for native/vectors/overlay-remove.json; the runner is
# native/overlay/collect/tests/remove.rs.
#
# Kinds of input:
# - deletable: Test-ChatOverlayRowDeletable of a row (kind, status, where)
# - say: Get-ChatOverlayDeleteSay
# - label: Get-ChatClaudeTabLabel of a title
# - leftovers: Get-ClaudeLeftovers of a transcript, over a Claude home
# - closetabs: Get-ChatCloseTabs over the open-tabs folder, with the windows
#   Get-Process answers for; the folder after
# - reload: Write-ChatReloadRequest into data/reload-request, as it is made
#   (Save-ChatRequest's carry of the earlier ones, its lock)
# - index: Remove-ChatIndexRow over a CSV
# - remove: the whole arm, Invoke-ChatOverlayActStep 'delete'|'archive': the
#   done and the events it says, the files left, the tombstone, the index,
#   the jobs log, the reload request, the manifest and the log lines; and the
#   close request asked (asked), a window's answers being the case's acks
#
# A case's files are under its data/ (Enter-NvData), named by paths relative
# to it, the Claude home at home/. An answer names a path as <D>/x, its
# slashes forward and the stamps it holds masked: a stamp is 'o' or the
# clock's own, and the clock is pinned. Cases 9 and 10 of the arm (a job queued
# for the chat) are the PowerShell fallback's: the Rust host sends those to
# the step (remove::needs_step), and its runner does not run them.
#
# What Get-Process answers is this generator's: a window host's start (hosts)
# and whether Code runs (code). A registry entry is alive (ChatqAliveSeam).

$script:NvOverlayRemoveNow = '2026-10-15T05:00:00.000Z'

function Get-NvOverlayRemoveSid([int]$N) { 'aaaaaaaa-0000-4000-8000-' + $N.ToString('x12') }

function Get-NvOverlayRemoveLine([string]$Sid, [string]$Prompt) {
    '{"type":"user","message":{"role":"user","content":"' + $Prompt + '"},"timestamp":"2026-10-15T01:00:00.000Z","sessionId":"' + $Sid + '","cwd":"C:\\p\\hc"}'
}

function Get-NvOverlayRemoveText([string]$Sid, [string]$Prompt, [string]$More = '') {
    (Get-NvOverlayRemoveLine $Sid $Prompt) + "`n" + $(if ($More) { $More + "`n" } else { '' })
}

function Get-NvOverlayRemoveRow([int]$N, [string]$Title = 'the first prompt', $More = $null) {
    $sid = Get-NvOverlayRemoveSid $N
    $r = [ordered]@{ key = "s:$sid"; sessionId = $sid; cwd = 'C:\p\hc'; title = $Title; kind = 'session'; status = 'idle'; where = 'vscode' }
    if ($More) { foreach ($k in $More.Keys) { $r[$k] = $More[$k] } }
    return $r
}

# the transcript a chat has under the Claude home, at its folder's slug
function Get-NvOverlayRemoveFile([int]$N, [string]$Prompt = 'the first prompt', [string]$More = '', [string]$Slug = 'C--p-hc') {
    $sid = Get-NvOverlayRemoveSid $N
    [ordered]@{ path = "home/projects/$Slug/$sid.jsonl"; text = (Get-NvOverlayRemoveText $sid $Prompt $More) }
}

function Get-NvOverlayRemoveEntry([int]$N, [int]$EntryPid, [string]$Status = 'idle', [string]$Ep = 'claude-vscode', [string]$Kind = 'interactive') {
    [ordered]@{ pid = $EntryPid; sessionId = (Get-NvOverlayRemoveSid $N); status = $Status; kind = $Kind; entrypoint = $Ep; cwd = 'C:\p\hc' }
}

# a window's open-tabs file, its host's start and the tabs it holds
function Get-NvOverlayRemoveTabs([int]$HostPid, $Tabs, [string]$Started = '', $Labels = $null) {
    $t = @(foreach ($x in @($Tabs)) { '{"sessionId":"' + (Get-NvOverlayRemoveSid $x[0]) + '","label":"' + $x[1] + '","cwd":"' + ([string]$x[2]).Replace('\', '\\') + '","front":false}' }) -join ','
    $s = if ($Started) { ',"started":' + $Started } else { '' }
    # the Claude tab labels of the window, as extension.js writeTabs lists them
    $l = if ($null -ne $Labels) { ',"labels":[' + ((@($Labels) | ForEach-Object { '"' + $_ + '"' }) -join ',') + ']' } else { '' }
    [ordered]@{ name = "$HostPid.json"; text = '{"window":"w' + $HostPid + '"' + $s + ',"tabs":[' + $t + ']' + $l + '}' }
}

function New-NvOverlayRemoveCase([string]$Name, [string]$Kind, $Fields) {
    $i = [ordered]@{ kind = $Kind }
    foreach ($k in $Fields.Keys) { $i[$k] = $Fields[$k] }
    [ordered]@{ name = $Name; input = $i }
}

# --- the fixture ---------------------------------------------------------------

function Set-NvOverlayRemoveFiles($In, [string]$Dir) {
    # the files a case names, under its data/
    $u8 = $script:NvUtf8
    $abs = { param([string]$Rel) Join-Path $Dir ($Rel.Replace('/', [IO.Path]::DirectorySeparatorChar)) }
    $null = New-Item -ItemType Directory -Path (Join-Path $Dir 'home\projects') -Force
    foreach ($f in @(if (Get-NvHas $In 'files') { $In.files })) {
        $p = & $abs ([string]$f.path)
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
        if (Get-NvHas $f 'parts') {
            $fs = [IO.File]::Create($p)
            try {
                foreach ($x in @($f.parts)) {
                    $b = if (Get-NvHas $x 'fill') { $script:NvUtf8.GetBytes(('x' * [int]$x.fill)) } else { $u8.GetBytes([string]$x.text) }
                    $fs.Write($b, 0, $b.Length)
                }
            }
            finally { $fs.Dispose() }
        }
        else { [IO.File]::WriteAllBytes($p, $u8.GetBytes([string]$f.text)) }
    }
    foreach ($e in @(if (Get-NvHas $In 'registry') { $In.registry })) {
        $d = Join-Path $Dir 'home\sessions'
        $null = New-Item -ItemType Directory -Path $d -Force
        $o = [ordered]@{ pid = [int]$e.pid; sessionId = [string]$e.sessionId; cwd = [string]$e.cwd; status = [string]$e.status; kind = [string]$e.kind; entrypoint = [string]$e.entrypoint }
        [IO.File]::WriteAllBytes((Join-Path $d "$([int]$e.pid).json"), $u8.GetBytes((ConvertTo-NvJson $o -Compress)))
    }
    foreach ($t in @(if (Get-NvHas $In 'tabs') { $In.tabs })) {
        $d = Join-Path $Dir 'open-tabs'
        $null = New-Item -ItemType Directory -Path $d -Force
        [IO.File]::WriteAllBytes((Join-Path $d ([string]$t.name)), $u8.GetBytes([string]$t.text))
    }
    foreach ($j in @(if (Get-NvHas $In 'jobs') { $In.jobs })) {
        $d = Join-Path $Dir 'queue'
        $null = New-Item -ItemType Directory -Path $d -Force
        $o = [ordered]@{ id = [string]$j.id; seq = [int]$j.seq; kind = 'prompt'; state = [string]$j.state; sessionId = [string]$j.sessionId; title = [string]$j.title; createdAt = '2026-10-15T04:00:00.000Z' }
        if (Get-NvHas $j 'auto') { $o['auto'] = [bool]$j.auto }
        [IO.File]::WriteAllBytes((Join-Path $d "$([string]$j.id).json"), $u8.GetBytes((ConvertTo-NvJson $o -Compress)))
    }
    if ((Get-NvHas $In 'index') -and $null -ne $In.index) {
        $text = ([string]$In.index).Replace('{D}', $Dir)
        [IO.File]::WriteAllBytes((Join-Path $Dir 'chat-index.csv'), $u8.GetBytes($text))
    }
    if ((Get-NvHas $In 'dest') -and $In.dest) {
        $d = Join-Path $Dir ('archive\claude\' + [string]$In.dest)
        $null = New-Item -ItemType Directory -Path $d -Force
        [IO.File]::WriteAllBytes((Join-Path $d 'manifest.json'), $u8.GetBytes('{}'))
    }
    if (Get-NvHas $In 'before') {
        # the request already there: those written agoSec before the clock
        # (the case that holds the lock has the real clock, so its are the real
        # clock's)
        $now = if ((Get-NvHas $In 'real') -and $In.real) { [DateTimeOffset]::UtcNow } else { [DateTimeOffset]::Parse($script:NvOverlayRemoveNow, $script:NvInv) }
        $reqs = @(foreach ($b in @($In.before)) {
                $at = $now.AddSeconds(-[double]$b.agoSec).ToString('o', $script:NvInv)
                '{"id":"' + [string]$b.id + '","kind":"deleted","cwd":"C:\\p","title":"old","busy":false,"away":null,"at":"' + $at + '"}'
            })
        $text = if ($reqs.Count -eq 1) { $reqs[0] } else { $reqs[$reqs.Count - 1].TrimEnd('}') + ',"earlier":[' + ($reqs[0..($reqs.Count - 2)] -join ',') + ']}' }
        [IO.File]::WriteAllBytes((Join-Path $Dir 'reload-request'), $u8.GetBytes($text))
    }
}

# --- the answer --------------------------------------------------------------------

function ConvertTo-NvOverlayRemoveNorm($V, [string]$Dir) {
    # a value with every path made <D>/x, slashes forward; stamps shaped as
    # 'o' (local or UTC) masked, a stamp being the clock's own
    if ($null -eq $V) { return $null }
    if ($V -is [string]) {
        $s = $V
        if ($s -match '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{7}(Z|[+-]\d\d:\d\d)$') { return '<o>' }
        if ($s.StartsWith($Dir, [StringComparison]::OrdinalIgnoreCase)) { $s = '<D>' + $s.Substring($Dir.Length) }
        return $s.Replace('\', '/')
    }
    if ($V -is [System.Collections.IDictionary]) {
        $o = [ordered]@{}
        # PSBase: a key named keys (a balloon's) would answer $V.Keys itself
        foreach ($k in @($V.PSBase.Keys)) { $o[[string]$k] = ConvertTo-NvOverlayRemoveNorm $V[$k] $Dir }
        return $o
    }
    if ($V -is [System.Management.Automation.PSCustomObject]) {
        $o = [ordered]@{}
        foreach ($p in $V.PSObject.Properties) { $o[$p.Name] = ConvertTo-NvOverlayRemoveNorm $p.Value $Dir }
        return $o
    }
    if ($V -is [System.Collections.IEnumerable]) { return , @(foreach ($x in $V) { , (ConvertTo-NvOverlayRemoveNorm $x $Dir) }) }
    return $V
}

function Get-NvOverlayRemoveTree([string]$Dir) {
    # the files under a data/, relative, sorted: but the logs and the locks
    $skip = '^(logs|signal\.lock|index\.lock)'
    $out = @(foreach ($f in @(Get-ChildItem -LiteralPath $Dir -Recurse -File -Force -EA SilentlyContinue)) {
            $rel = $f.FullName.Substring($Dir.Length).TrimStart('\', '/').Replace('\', '/')
            if ($rel -notmatch $skip) { $rel }
        })
    return , @($out | Sort-Object { $_.ToLowerInvariant() })
}

function Get-NvOverlayRemoveReload([string]$Dir) {
    # data/reload-request, parsed: the request's own stamps masked, the earlier
    # ones as how long before the clock they were
    $p = Join-Path $Dir 'reload-request'
    if (-not (Test-Path -LiteralPath $p)) { return $null }
    $text = [IO.File]::ReadAllText($p)
    $o = Read-NvJson $text
    $now = [DateTimeOffset]::Parse($script:NvOverlayRemoveNow, $script:NvInv)
    $keys = [ordered]@{}
    foreach ($k in $o.PSObject.Properties) {
        if ($k.Name -eq 'earlier') {
            $keys[$k.Name] = @(foreach ($e in @($k.Value)) {
                    $m = [ordered]@{}
                    foreach ($q in $e.PSObject.Properties) { $m[$q.Name] = if ($q.Name -eq 'at') { [int](($now - [DateTimeOffset]::Parse([string]$q.Value, $script:NvInv)).TotalSeconds) } else { $q.Value } }
                    $m
                })
        }
        elseif ($k.Name -eq 'id') { $keys[$k.Name] = if ([string]$k.Value -match '^[0-9a-f]{8}-([0-9a-f]{4}-){3}[0-9a-f]{12}$') { '<guid>' } else { $k.Value } }
        else { $keys[$k.Name] = $k.Value }
    }
    # the keys as the file wrote them, in order, for the field order
    $keys['<order>'] = @($o.PSObject.Properties | ForEach-Object { $_.Name })
    return ConvertTo-NvOverlayRemoveNorm $keys $Dir
}

function Get-NvOverlayRemoveLines([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return }
    [IO.File]::ReadAllText($Path).Split("`n") | Where-Object { $_ }
}

function Get-NvOverlayRemoveIndex([string]$Dir) {
    $p = Join-Path $Dir 'chat-index.csv'
    if (-not (Test-Path -LiteralPath $p)) { return $null }
    $rows = @(Import-Csv -LiteralPath $p | ForEach-Object { [ordered]@{ Path = [string]$_.Path; Id = [string]$_.Id; Title = [string]$_.Title } })
    return ConvertTo-NvOverlayRemoveNorm $rows $Dir
}

# the whole arm under one case's rig, in a function of its own so that what it
# defines (Get-Process, the log) is the tool's callees' to find
function Invoke-NvOverlayRemoveRun($In, [string]$Dir, [scriptblock]$Do) {
    $script:NvOverlayRemoveHosts = @{}
    $script:NvOverlayRemoveCode = $false
    foreach ($h in @(if (Get-NvHas $In 'hosts') { $In.hosts })) { $script:NvOverlayRemoveHosts[[int]$h.pid] = $h.startMs }
    if ((Get-NvHas $In 'code') -and $In.code) { $script:NvOverlayRemoveCode = $true }
    $script:NvOverlayRemoveLog = [System.Collections.Generic.List[object]]::new()
    $wasHome = $script:ChatClaudeHome
    $wasAlive = $script:ChatqAliveSeam
    $wasStamp = $script:ChatIndexStamp
    $script:ChatClaudeHome = Join-Path $Dir 'home'
    $script:ChatqAliveSeam = { param($Entry) $true }
    $script:ChatIndexStamp = $null
    # the close request's wait is short here, and the windows' answers are the
    # case's acks, written as the request is (the extension's part)
    $wasAckSec = $script:ChatCloseAckSeconds
    $wasAckPoll = $script:ChatCloseAckPollMs
    $wasSeam = $script:ChatCloseRequestSeam
    $ackWait = 300
    if (Get-NvHas $In 'ackWait') { $ackWait = [double]$In.ackWait }
    $script:ChatCloseAckSeconds = $ackWait / 1000
    $script:ChatCloseAckPollMs = 25
    $script:NvOverlayRemoveAsked = $null
    $script:NvOverlayRemoveAcksDir = Join-Path $Dir 'close-ack'
    $script:NvOverlayRemoveAcks = @(if (Get-NvHas $In 'acks') { $In.acks })
    $script:ChatCloseRequestSeam = {
        param($Req)
        $script:NvOverlayRemoveAsked = $Req
        if ($script:NvOverlayRemoveAcks.Count) { $null = New-Item -ItemType Directory -Path $script:NvOverlayRemoveAcksDir -Force }
        foreach ($a in $script:NvOverlayRemoveAcks) {
            $stale = (Get-NvHas $a 'stale') -and $a.stale
            $o = [ordered]@{ id = $(if ($stale) { 'stale' } else { [string]$Req.id }); answer = [string]$a.answer; at = '2026-10-15T05:00:00.000Z' }
            [IO.File]::WriteAllBytes((Join-Path $script:NvOverlayRemoveAcksDir "$([int]$a.pid).json"), $script:NvUtf8.GetBytes((ConvertTo-NvJson $o -Compress)))
        }
    }
    function Get-Process {
        [CmdletBinding()] param([int]$Id, [string[]]$Name)
        if ($Name) {
            if ($Name -contains 'Code' -and $script:NvOverlayRemoveCode) { [pscustomobject]@{ Id = 1; ProcessName = 'Code' } }
            return
        }
        if (-not $script:NvOverlayRemoveHosts.ContainsKey($Id)) { return }
        $ms = $script:NvOverlayRemoveHosts[$Id]
        $p = [pscustomobject]@{ Id = $Id }
        if ($null -ne $ms) { $p | Add-Member -NotePropertyName StartTime -NotePropertyValue ([DateTimeOffset]::FromUnixTimeMilliseconds([int64]$ms).LocalDateTime) }
        else { $p | Add-Member -MemberType ScriptProperty -Name StartTime -Value { throw 'Access is denied' } }
        $p
    }
    function Write-ChatOverlayLog {
        param([string]$Text, [switch]$Always)
        [void]$script:NvOverlayRemoveLog.Add([ordered]@{ text = $Text; always = [bool]$Always })
    }
    $hold = $null
    $lock = $null
    try {
        if ((Get-NvHas $In 'hold') -and $In.hold) {
            # read-shared: Describe reads it, Remove-Item does not
            $hold = [IO.File]::Open((Join-Path $Dir ([string]$In.hold).Replace('/', '\')), 'Open', 'Read', 'Read')
        }
        if ((Get-NvHas $In 'lock') -and $In.lock) { $lock = [IO.File]::Open((Join-Path $Dir 'signal.lock'), 'OpenOrCreate', 'ReadWrite', 'None') }
        return (& $Do)
    }
    finally {
        if ($hold) { $hold.Dispose() }
        if ($lock) { $lock.Dispose() }
        Remove-Item -LiteralPath 'Function:\Get-Process' -EA SilentlyContinue
        Remove-Item -LiteralPath 'Function:\Write-ChatOverlayLog' -EA SilentlyContinue
        $script:ChatClaudeHome = $wasHome
        $script:ChatqAliveSeam = $wasAlive
        $script:ChatIndexStamp = $wasStamp
        $script:ChatCloseAckSeconds = $wasAckSec
        $script:ChatCloseAckPollMs = $wasAckPoll
        $script:ChatCloseRequestSeam = $wasSeam
        if ((Get-Command Get-Process).CommandType -ne 'Cmdlet') { throw 'Get-Process is still this generator''s function' }
    }
}

function Use-NvOverlayRemoveClock([bool]$Real, [scriptblock]$Do) {
    # the lock's 3 s of tries count on a clock that moves: a case that holds
    # it has the real one
    Use-NvTimeZone 'UTC' {
        if ($Real) { & $Do } else { Use-NvClock $script:NvOverlayRemoveNow $Do }
    }
}

Register-NvVector -Name 'overlay-remove' -About 'The panel''s delete and archive as the Rust host does them itself: Test-ChatOverlayRowDeletable, Get-ChatOverlayDeleteSay, Get-ClaudeLeftovers, Get-ChatCloseTabs over the open-tabs folder, Write-ChatReloadRequest and its carry of the earlier requests, Remove-ChatIndexRow, and the whole arm - Invoke-ChatOverlayActStep delete|archive - as the events it says, the files, tombstone, index, jobs log, reload request, manifest and log lines it leaves' -Cases {
    $ko = U '\uD55C\uAE00'
    $longKo = ($ko * 40)
    $mc = { param($n, $k, $f) New-NvOverlayRemoveCase $n $k $f }
    $sid = { param($n) Get-NvOverlayRemoveSid $n }

    # --- deletable -------------------------------------------------------------
    foreach ($d in @(
            ,@('a session at rest', 'session', 'idle', 'vscode')
            ,@('a session busy', 'session', 'busy', 'vscode')
            ,@('a session waiting', 'session', 'waiting', 'vscode')
            ,@('status in capitals', 'session', 'BUSY', 'vscode')
            ,@('status Waiting', 'session', 'Waiting', '')
            ,@('where terminal', 'session', 'idle', 'terminal')
            ,@('where Terminal', 'session', 'idle', 'Terminal')
            ,@('where run', 'session', 'idle', 'run')
            ,@('where RUN, busy', 'session', 'busy', 'RUN')
            ,@('a job row, busy', 'job', 'busy', 'terminal')
            ,@('no kind', '', 'busy', 'run')
            ,@('a kind in capitals', 'SESSION', 'busy', 'vscode')
            ,@('a recent row', 'recent', 'busy', '')
        )) {
        & $mc ('deletable: ' + $d[0]) 'deletable' ([ordered]@{ row = [ordered]@{ kind = $d[1]; status = $d[2]; where = $d[3] } })
    }
    # chatrm deletes a Claude chat's files only: another provider's session is not offered
    foreach ($d in @(
            ,@('a Codex session at rest is not (chatrm deletes Claude chats only)', 'session', 'codex')
            ,@('an Antigravity session at rest is not', 'session', 'antigravity')
            ,@('a Claude session at rest, provider in capitals', 'session', 'Claude')
            ,@('a Codex row that is not a session', 'job', 'codex')
        )) {
        & $mc ('deletable: ' + $d[0]) 'deletable' ([ordered]@{ row = [ordered]@{ kind = $d[1]; provider = $d[2]; status = 'idle'; where = 'vscode' } })
    }
    & $mc 'deletable: a row with no fields' 'deletable' ([ordered]@{ row = [ordered]@{} })

    # --- say ---------------------------------------------------------------------
    foreach ($done in $true, $false) {
        foreach ($arc in $false, $true) {
            foreach ($t in 'Deleted "x".', '') {
                foreach ($warn in $false, $true) {
                    & $mc ("say: done $done archive $arc text '$t'" + $(if ($warn) { ' warn' } else { '' })) 'say' ([ordered]@{ done = $done; archive = $arc; say = $t; warn = $warn })
                }
            }
        }
    }

    # --- label -------------------------------------------------------------------
    foreach ($t in @('', 'T', ('a' * 25), ('a' * 26), 'Notification items on demo (fork)', ($ko * 30))) {
        & $mc ("label: '" + $(if ($t.Length -gt 30) { $t.Substring(0, 30) + '...' } else { $t }) + "' ($($t.Length))") 'label' ([ordered]@{ title = $t })
    }

    # --- leftovers -----------------------------------------------------------------
    $n = 40
    $sidL = & $sid $n
    $plan = '{"type":"user","slug":"cozy-plan","message":{"role":"user","content":"a"}}' + "`n"
    $lf = { param($rel, $text) [ordered]@{ path = $rel; text = $text } }
    $tx = Get-NvOverlayRemoveFile $n 'first' ('{"slug":"cozy-plan"}')
    & $mc 'leftovers: every kind' 'leftovers' ([ordered]@{ n = $n; files = @(
                $tx
                (& $lf "home/projects/C--p-hc/$sidL/subagents/a.jsonl" 'x')
                (& $lf "home/file-history/$sidL/v1" 'x')
                (& $lf "home/session-env/$sidL/e" 'x')
                (& $lf "home/tasks/$sidL/t" 'x')
                (& $lf "home/debug/$sidL.txt" 'x')
                (& $lf "home/security/security_warnings_state_$sidL.json" 'x')
                (& $lf "home/security/security_warnings_state_$sidL.lock" 'x')
                (& $lf "home/security_warnings_state_$sidL.json" 'x')
                (& $lf "home/telemetry/1p_failed_events.$sidL.0.json" 'x')
                (& $lf "home/telemetry/other.json" 'x')
                (& $lf "home/todos/$sidL-agent-$sidL.json" 'x')
                (& $lf "home/todos/zzz.json" 'x')
                (& $lf "home/jobs/aaaaaaaa/state.json" ('{"sessionId":"' + $sidL + '"}'))
                (& $lf "home/jobs/bbbbbbbb/state.json" '{"sessionId":"someone-else"}')
                (& $lf "home/jobs/cccccccc/state.json" '{ not json')
                (& $lf "home/jobs/dddddddd/other.json" '{}')
                (& $lf 'home/plans/cozy-plan.md' 'plan')
                (& $lf 'home/plans/cozy-plan-agent-1.md' 'plan')
                (& $lf 'home/plans/cozy-plan-other.md' 'plan')
            ) })
    & $mc 'leftovers: a plan a sibling chat names at its head is the sibling''s' 'leftovers' ([ordered]@{ n = $n; files = @(
                $tx
                (& $lf 'home/projects/C--p-hc/bbbbbbbb-0000-4000-8000-000000000001.jsonl' ('{"slug":"cozy-plan"}' + "`n"))
                (& $lf 'home/plans/cozy-plan.md' 'plan')
            ) })
    & $mc 'leftovers: a plan a sibling chat names only at its tail (over 1 MB)' 'leftovers' ([ordered]@{ n = $n; files = @(
                $tx
                [ordered]@{ path = 'home/projects/C--p-hc/bbbbbbbb-0000-4000-8000-000000000001.jsonl'; parts = @([ordered]@{ fill = 1100000 }, [ordered]@{ text = "`n" + '{"slug":"cozy-plan"}' }) }
                (& $lf 'home/plans/cozy-plan.md' 'plan')
            ) })
    & $mc 'leftovers: a plan a sibling chat names only in its middle (over 1 MB) is not shared' 'leftovers' ([ordered]@{ n = $n; files = @(
                $tx
                [ordered]@{ path = 'home/projects/C--p-hc/bbbbbbbb-0000-4000-8000-000000000001.jsonl'; parts = @([ordered]@{ fill = 600000 }, [ordered]@{ text = "`n" + '{"slug":"cozy-plan"}' + "`n" }, [ordered]@{ fill = 600000 }) }
                (& $lf 'home/plans/cozy-plan.md' 'plan')
            ) })
    & $mc 'leftovers: a sibling in another project is not looked in' 'leftovers' ([ordered]@{ n = $n; files = @(
                $tx
                (& $lf 'home/projects/D--other/bbbbbbbb-0000-4000-8000-000000000001.jsonl' ('{"slug":"cozy-plan"}' + "`n"))
                (& $lf 'home/plans/cozy-plan.md' 'plan')
            ) })
    & $mc 'leftovers: a slug that is not letters, digits and dashes' 'leftovers' ([ordered]@{ n = $n; files = @(
                (Get-NvOverlayRemoveFile $n 'first' ('{"slug":"a_b"}'))
                (& $lf 'home/plans/a_b.md' 'plan')
            ) })
    & $mc 'leftovers: the last slug of the file is the one' 'leftovers' ([ordered]@{ n = $n; files = @(
                (Get-NvOverlayRemoveFile $n 'first' ('{"slug":"old-one"}' + "`n" + '{"slug": "cozy-plan"}'))
                (& $lf 'home/plans/old-one.md' 'plan')
                (& $lf 'home/plans/Cozy-Plan.md' 'plan')
            ) })
    & $mc 'leftovers: no plans folder, nothing else' 'leftovers' ([ordered]@{ n = $n; files = @($tx) })

    # --- closetabs -----------------------------------------------------------------
    $ct = Get-NvOverlayRemoveFile 50 'a chat with tabs'
    $tabsOf = { param($pid_, $list, $st) Get-NvOverlayRemoveTabs $pid_ $list $st }
    $start = '1760504400000'
    & $mc 'closetabs: two windows have it, a third has another chat' 'closetabs' ([ordered]@{ n = 50; title = 'a chat with tabs'; files = @($ct)
            tabs = @((& $tabsOf 4100 @(, @(50, 'first', 'C:\p\hc')) $start), (& $tabsOf 4200 @(, @(50, 'second', 'C:\p\hc2')) $start), (& $tabsOf 4300 @(, @(51, 'other', 'C:\p')) $start))
            hosts = @([ordered]@{ pid = 4100; startMs = 1760504400000 }, [ordered]@{ pid = 4200; startMs = 1760504400000 }, [ordered]@{ pid = 4300; startMs = 1760504400000 }) })
    & $mc 'closetabs: a window whose host is gone is removed' 'closetabs' ([ordered]@{ n = 50; title = 'a chat with tabs'; files = @($ct)
            tabs = @((& $tabsOf 4100 @(, @(50, 'first', 'C:\p\hc')) $start), (& $tabsOf 4200 @(, @(50, 'second', 'C:\p\hc')) $start))
            hosts = @([ordered]@{ pid = 4100; startMs = 1760504400000 }) })
    & $mc 'closetabs: a pid reused (started 301 s apart) is removed, 299 s kept' 'closetabs' ([ordered]@{ n = 50; title = 'a chat with tabs'; files = @($ct)
            tabs = @((& $tabsOf 4100 @(, @(50, 'first', 'C:\p\hc')) $start), (& $tabsOf 4200 @(, @(50, 'second', 'C:\p\hc')) $start))
            hosts = @([ordered]@{ pid = 4100; startMs = 1760504701000 }, [ordered]@{ pid = 4200; startMs = 1760504699000 }) })
    & $mc 'closetabs: a file caught mid-write is skipped, and a BOM let past' 'closetabs' ([ordered]@{ n = 50; title = 'a chat with tabs'; files = @($ct)
            tabs = @([ordered]@{ name = '4100.json'; text = '{"window":"w4100","tabs":[{"sessionId":"' }, [ordered]@{ name = '4200.json'; text = ([string][char]0xFEFF) + (& $tabsOf 4200 @(, @(50, 'second', 'C:\p\hc')) $start).text }, [ordered]@{ name = 'notes.json'; text = '{}' }, [ordered]@{ name = '4300.txt'; text = '{}' })
            hosts = @([ordered]@{ pid = 4100; startMs = 1760504400000 }, [ordered]@{ pid = 4200; startMs = 1760504400000 }) })
    & $mc 'closetabs: a window with the chat twice gives one entry; ids in capitals' 'closetabs' ([ordered]@{ n = 50; title = 'a chat with tabs'; files = @($ct)
            tabs = @([ordered]@{ name = '4100.json'; text = ('{"window":"w","tabs":[{"sessionId":"' + (Get-NvOverlayRemoveSid 50).ToUpperInvariant() + '","label":"A","cwd":"C:\\x"},{"sessionId":"' + (Get-NvOverlayRemoveSid 50) + '","label":"B","cwd":"C:\\y"}]}') })
            hosts = @([ordered]@{ pid = 4100; startMs = 1760504400000 }) })
    & $mc 'closetabs: an entry marked shared is none, one marked false is' 'closetabs' ([ordered]@{ n = 50; title = 'a chat with tabs'; files = @($ct)
            tabs = @(foreach ($x in @(@(4100, 'true'), @(4200, 'false'))) { [ordered]@{ name = "$($x[0]).json"; text = ('{"window":"w","tabs":[{"sessionId":"' + (Get-NvOverlayRemoveSid 50) + '","label":"A","cwd":"C:\\x","shared":' + $x[1] + '}]}') } })
            hosts = @([ordered]@{ pid = 4100; startMs = 1760504400000 }, [ordered]@{ pid = 4200; startMs = 1760504400000 }) })
    & $mc 'closetabs: no folder' 'closetabs' ([ordered]@{ n = 50; title = 'a chat with tabs'; files = @($ct); hosts = @() })
    # no start written in the file: the host's is never looked at (a real
    # StartTime that throws is caught as not reused; a vector's stand-in
    # cannot throw as .NET does, so none is made to)
    & $mc 'closetabs: a window file that writes no start is alive by its host alone' 'closetabs' ([ordered]@{ n = 50; title = 'a chat with tabs'; files = @($ct)
            tabs = @((& $tabsOf 4200 @(, @(50, 'second', 'C:\p\hc')) ''))
            hosts = @([ordered]@{ pid = 4200; startMs = $null }) })

    # --- reload ------------------------------------------------------------------
    $tabEntry = [ordered]@{ sessionId = (& $sid 60); label = 'first'; title = 'a chat'; hostPid = 4100; cwd = 'C:\p\hc'; home = 'C:\home' }
    & $mc 'reload: a first request' 'reload' ([ordered]@{ title = 'a chat'; cwd = 'C:\p\hc'; rkind = 'deleted'; busy = $false })
    & $mc 'reload: busy, archived, with a tab to close' 'reload' ([ordered]@{ title = 'a chat'; cwd = ''; rkind = 'archived'; busy = $true; closeTabs = @($tabEntry) })
    & $mc 'reload: two earlier ones are carried, the older than 60 s dropped, the same id dropped' 'reload' ([ordered]@{ title = 'a chat'; cwd = 'C:\p\hc'; rkind = 'deleted'; busy = $false
            before = @([ordered]@{ id = 'e0'; agoSec = 90 }, [ordered]@{ id = 'e1'; agoSec = 50 }, [ordered]@{ id = 'e2'; agoSec = 20 }) })
    & $mc 'reload: 101 earlier ones, the last 99 carried' 'reload' ([ordered]@{ title = 'a chat'; cwd = 'C:\p\hc'; rkind = 'deleted'; busy = $false
            before = @(0..100 | ForEach-Object { [ordered]@{ id = "e$_"; agoSec = 55 - [int][Math]::Floor($_ / 2.5) } }) })
    & $mc 'reload: one earlier, written whole as an older script did' 'reload' ([ordered]@{ title = $ko; cwd = 'C:\p\hc'; rkind = 'deleted'; busy = $false; before = @([ordered]@{ id = 'e0'; agoSec = 10 }) })
    & $mc 'reload: a file that is not a request is none' 'reload' ([ordered]@{ title = 'a chat'; cwd = 'C:\p'; rkind = 'deleted'; busy = $false; raw = '[1,2]' })
    & $mc 'reload: the lock held: written alone, after 3 s' 'reload' ([ordered]@{ title = 'a chat'; cwd = 'C:\p\hc'; rkind = 'deleted'; busy = $false; lock = $true; before = @([ordered]@{ id = 'e0'; agoSec = 10 }); real = $true })

    # --- index ------------------------------------------------------------------
    $hdr = '"Provider","Path","Size","Mtime","Id","Title","Titled","Group","Hidden","When","First","Last","Cwd","NoCwd"'
    $row = { param($p, $id, $t) '"claude","' + $p + '","10","20","' + $id + '","' + $t + '","False","g","False","2026-10-15","f","l","C:\p","False"' }
    $idx = { param($rows, [string]$Eol = "`r`n", [bool]$Bom = $false) $(if ($Bom) { [string][char]0xFEFF } else { '' }) + $hdr + $Eol + (($rows) -join $Eol) + $Eol }
    $t = '{D}\home\projects\C--p-hc\' + (& $sid 70) + '.jsonl'
    $o = '{D}\home\projects\C--p-hc\' + (& $sid 71) + '.jsonl'
    & $mc 'index: the row dropped, the others kept' 'index' ([ordered]@{ n = 70; text = (& $idx @((& $row $t (& $sid 70) 'one'), (& $row $o (& $sid 71) 'two'))) })
    & $mc 'index: a BOM, quoted commas and doubled quotes' 'index' ([ordered]@{ n = 70; text = (& $idx @((& $row $o (& $sid 71) 'a, b ""q"" c'), (& $row $t (& $sid 70) 'one'), (& $row $o (& $sid 72) 'three')) "`r`n" $true) })
    & $mc 'index: a title with a newline in it' 'index' ([ordered]@{ n = 70; text = (& $idx @((& $row $o (& $sid 71) "two`r`nlines"), (& $row $t (& $sid 70) 'one'))) })
    & $mc 'index: the path in another case' 'index' ([ordered]@{ n = 70; text = (& $idx @((& $row $t.ToUpperInvariant().Replace('{D}', '{D}') (& $sid 70) 'one'), (& $row $o (& $sid 71) 'two'))); upper = $true })
    & $mc 'index: no row for it, the file untouched' 'index' ([ordered]@{ n = 70; text = (& $idx @((& $row $o (& $sid 71) 'two'))) })
    & $mc 'index: LF line ends, the last row without one' 'index' ([ordered]@{ n = 70; text = ((& $idx @((& $row $o (& $sid 71) 'two'), (& $row $t (& $sid 70) 'one')) "`n").TrimEnd("`n")) })
    & $mc 'index: no index at all' 'index' ([ordered]@{ n = 70; text = $null })

    # --- remove: the whole arm ----------------------------------------------------
    $dr = { param($n, $v = 'delete') "$v s:$(& $sid $n)" }
    $home1 = 'C:\p\hc'
    & $mc 'remove 1: the row is gone' 'remove' ([ordered]@{ verb = 'delete s:gone'; row = $null })
    & $mc 'remove 1b: archive, the row is gone' 'remove' ([ordered]@{ verb = 'archive s:gone'; row = $null })
    & $mc 'remove 2: no session id' 'remove' ([ordered]@{ verb = 'delete s:x'; row = [ordered]@{ key = 's:x'; sessionId = ''; cwd = ''; title = 'x'; kind = 'session'; status = 'idle'; where = 'vscode' } })
    & $mc 'remove 2b: the key is not the verb''s' 'remove' ([ordered]@{ verb = 'delete s:Y'; row = (Get-NvOverlayRemoveRow 1) })
    foreach ($d in @(
            ,@('busy', @{ status = 'busy' })
            ,@('waiting', @{ status = 'waiting' })
            ,@('terminal', @{ where = 'terminal' })
            ,@('run, archive', @{ where = 'run' })
            ,@('BUSY in capitals', @{ status = 'BUSY' })
        )) {
        $verb = if ($d[0] -like '*archive') { 'archive' } else { 'delete' }
        & $mc ('remove 3: not deletable: ' + $d[0]) 'remove' ([ordered]@{ verb = (& $dr 2 $verb); row = (Get-NvOverlayRemoveRow 2 'the first prompt' $d[1]); files = @((Get-NvOverlayRemoveFile 2)) })
    }
    & $mc 'remove 3b: a job row is deletable' 'remove' ([ordered]@{ verb = 'delete s:' + (& $sid 2); row = (Get-NvOverlayRemoveRow 2 'a job' @{ kind = 'job'; status = 'busy'; where = 'run' }); files = @((Get-NvOverlayRemoveFile 2)) })
    & $mc 'remove 4: a queued prompt runs in it (sdk entrypoint)' 'remove' ([ordered]@{ verb = (& $dr 3); row = (Get-NvOverlayRemoveRow 3); files = @((Get-NvOverlayRemoveFile 3)); registry = @((Get-NvOverlayRemoveEntry 3 5001 'idle' 'sdk-cli')) })
    & $mc 'remove 4b: sdk-ts, archive' 'remove' ([ordered]@{ verb = (& $dr 3 'archive'); row = (Get-NvOverlayRemoveRow 3); files = @((Get-NvOverlayRemoveFile 3)); registry = @((Get-NvOverlayRemoveEntry 3 5001 'idle' 'sdk-ts')) })
    & $mc 'remove 4c: SDK-CLI in capitals is no sdk entrypoint: a terminal' 'remove' ([ordered]@{ verb = (& $dr 3); row = (Get-NvOverlayRemoveRow 3); files = @((Get-NvOverlayRemoveFile 3)); registry = @((Get-NvOverlayRemoveEntry 3 5001 'idle' 'SDK-CLI')) })
    & $mc 'remove 5: a print-mode kind' 'remove' ([ordered]@{ verb = (& $dr 4); row = (Get-NvOverlayRemoveRow 4); files = @((Get-NvOverlayRemoveFile 4)); registry = @((Get-NvOverlayRemoveEntry 4 5001 'idle' 'claude-vscode' 'print')) })
    & $mc 'remove 5b: the registry says busy where the row said idle' 'remove' ([ordered]@{ verb = (& $dr 4); row = (Get-NvOverlayRemoveRow 4); files = @((Get-NvOverlayRemoveFile 4)); registry = @((Get-NvOverlayRemoveEntry 4 5001 'Busy')) })
    & $mc 'remove 5c: a registry entry of another chat does not count' 'remove' ([ordered]@{ verb = (& $dr 4); row = (Get-NvOverlayRemoveRow 4); files = @((Get-NvOverlayRemoveFile 4)); registry = @((Get-NvOverlayRemoveEntry 5 5001 'busy' 'cli')) })
    & $mc 'remove 6: open in a terminal' 'remove' ([ordered]@{ verb = (& $dr 5); row = (Get-NvOverlayRemoveRow 5); files = @((Get-NvOverlayRemoveFile 5)); registry = @((Get-NvOverlayRemoveEntry 5 5001 'idle' 'cli')) })
    & $mc 'remove 6b: a registry entry of a dead pid is none (here: a non-digit file is not read)' 'remove' ([ordered]@{ verb = (& $dr 5); row = (Get-NvOverlayRemoveRow 5); files = @((Get-NvOverlayRemoveFile 5)) })
    & $mc 'remove 7: not on disk' 'remove' ([ordered]@{ verb = (& $dr 6); row = (Get-NvOverlayRemoveRow 6) })
    & $mc 'remove 8: found only in another project' 'remove' ([ordered]@{ verb = (& $dr 7); row = (Get-NvOverlayRemoveRow 7); files = @((Get-NvOverlayRemoveFile 7 'moved with its folder' '' 'D--elsewhere')); index = (& $idx @((& $row ('{D}\home\projects\D--elsewhere\' + (& $sid 7) + '.jsonl') (& $sid 7) 'moved'), (& $row $o (& $sid 71) 'two'))) })
    & $mc 'remove 8b: the folder named by a cwd with no row cwd' 'remove' ([ordered]@{ verb = (& $dr 7); row = (Get-NvOverlayRemoveRow 7 'x' @{ cwd = '' }); files = @((Get-NvOverlayRemoveFile 7 'moved with its folder' '' 'D--elsewhere')) })
    & $mc 'remove 9: a job queued for it keeps it (the PowerShell step)' 'remove' ([ordered]@{ verb = (& $dr 8); row = (Get-NvOverlayRemoveRow 8); files = @((Get-NvOverlayRemoveFile 8)); jobs = @([ordered]@{ id = 'j1'; seq = 7; sessionId = (& $sid 8); state = 'queued'; title = 'later' }) })
    & $mc 'remove 10: a queued auto job is dropped, then it goes (the PowerShell step)' 'remove' ([ordered]@{ verb = (& $dr 8); row = (Get-NvOverlayRemoveRow 8); files = @((Get-NvOverlayRemoveFile 8)); jobs = @([ordered]@{ id = 'j2'; seq = 9; sessionId = (& $sid 8); state = 'queued'; title = 'continue'; auto = $true }) })
    $every = @(
        (Get-NvOverlayRemoveFile 9 'delete me' '{"slug":"cozy-plan"}')
        (& $lf "home/projects/C--p-hc/$(& $sid 9)/subagents/a.jsonl" 'x')
        (& $lf "home/file-history/$(& $sid 9)/v1" 'x')
        (& $lf "home/session-env/$(& $sid 9)/e" 'x')
        (& $lf "home/tasks/$(& $sid 9)/t" 'x')
        (& $lf "home/debug/$(& $sid 9).txt" 'x')
        (& $lf "home/security/security_warnings_state_$(& $sid 9).json" 'x')
        (& $lf "home/telemetry/1p.$(& $sid 9).0.json" 'x')
        (& $lf "home/todos/$(& $sid 9)-agent.json" 'x')
        (& $lf 'home/jobs/aaaaaaaa/state.json' ('{"sessionId":"' + (& $sid 9) + '"}'))
        (& $lf 'home/plans/cozy-plan.md' 'plan')
        (& $lf 'home/projects/C--p-hc/keepme.jsonl' (Get-NvOverlayRemoveText (& $sid 90) 'a sibling chat'))
        (& $lf 'home/file-history/other/v1' 'x')
    )
    $rowI = { param($n) & $row ('{D}\home\projects\C--p-hc\' + (& $sid $n) + '.jsonl') (& $sid $n) 'delete me' }
    & $mc 'remove 11: delete with every leftover; the tombstone, the index' 'remove' ([ordered]@{ verb = (& $dr 9); row = (Get-NvOverlayRemoveRow 9 'delete me'); files = $every; index = (& $idx @((& $rowI 9), (& $rowI 90))) })
    & $mc 'remove 12: a transcript another process holds open' 'remove' ([ordered]@{ verb = (& $dr 10); row = (Get-NvOverlayRemoveRow 10); files = @((Get-NvOverlayRemoveFile 10), (& $lf "home/tasks/$(& $sid 10)/t" 'x')); hold = "home/projects/C--p-hc/$(& $sid 10).jsonl"; index = (& $idx @((& $rowI 10))) })
    $other = Get-NvOverlayRemoveEntry 91 5002 'busy'
    $other2 = Get-NvOverlayRemoveEntry 92 5003 'waiting'
    & $mc 'remove 13: Code runs, the row has no cwd: busy is true' 'remove' ([ordered]@{ verb = (& $dr 11); row = (Get-NvOverlayRemoveRow 11 'x' @{ cwd = '' }); files = @((Get-NvOverlayRemoveFile 11)); registry = @($other); code = $true })
    & $mc 'remove 14: Code runs, the row has a cwd: busy is false (the live list has none)' 'remove' ([ordered]@{ verb = (& $dr 11); row = (Get-NvOverlayRemoveRow 11); files = @((Get-NvOverlayRemoveFile 11)); registry = @($other, $other2); code = $true })
    & $mc 'remove 14b: Code runs, no other chat working: busy is false even with no cwd' 'remove' ([ordered]@{ verb = (& $dr 11); row = (Get-NvOverlayRemoveRow 11 'x' @{ cwd = '' }); files = @((Get-NvOverlayRemoveFile 11)); registry = @((Get-NvOverlayRemoveEntry 93 5004 'idle')); code = $true })
    & $mc 'remove 14c: a cwd with a trailing slash, an idle other: busy false' 'remove' ([ordered]@{ verb = (& $dr 11); row = (Get-NvOverlayRemoveRow 11 'x' @{ cwd = 'C:\p\hc\' }); files = @((Get-NvOverlayRemoveFile 11)); registry = @($other); code = $true })
    & $mc 'remove 14d: no Code, no reload request' 'remove' ([ordered]@{ verb = (& $dr 11); row = (Get-NvOverlayRemoveRow 11); files = @((Get-NvOverlayRemoveFile 11)); code = $false })
    $tabs2 = @((Get-NvOverlayRemoveTabs 4100 @(, @(12, 'first', 'C:\p\hc')) $start), (Get-NvOverlayRemoveTabs 4200 @(, @(12, 'second', 'C:\p\hc2')) $start), (Get-NvOverlayRemoveTabs 4300 @(, @(13, 'other', 'C:\p\hc')) $start))
    $hosts3 = @([ordered]@{ pid = 4100; startMs = 1760504400000 }, [ordered]@{ pid = 4200; startMs = 1760504400000 }, [ordered]@{ pid = 4300; startMs = 1760504400000 })
    & $mc 'remove 15: delete with two windows'' tabs, a request before it' 'remove' ([ordered]@{ verb = (& $dr 12); row = (Get-NvOverlayRemoveRow 12); files = @((Get-NvOverlayRemoveFile 12)); tabs = $tabs2; hosts = $hosts3; code = $true
            before = @([ordered]@{ id = 'e0'; agoSec = 30 }) })
    & $mc 'remove 15b: the same, a window whose host is gone: its file removed' 'remove' ([ordered]@{ verb = (& $dr 12); row = (Get-NvOverlayRemoveRow 12); files = @((Get-NvOverlayRemoveFile 12)); tabs = $tabs2; hosts = @($hosts3[0], $hosts3[2]); code = $true })
    & $mc 'remove 16: archive of an idle chat open in a window with its tab' 'remove' ([ordered]@{ verb = (& $dr 14 'archive'); row = (Get-NvOverlayRemoveRow 14 'archive me'); files = @((Get-NvOverlayRemoveFile 14 'archive me'), (& $lf "home/tasks/$(& $sid 14)/t" 'x'), (& $lf "home/debug/$(& $sid 14).txt" 'x'))
            registry = @((Get-NvOverlayRemoveEntry 14 5010)); tabs = @((Get-NvOverlayRemoveTabs 4100 @(, @(14, 'first', 'C:\p\hc')) $start)); hosts = @($hosts3[0]); code = $true; index = (& $idx @((& $rowI 14))) })
    & $mc 'remove 17: archive of a chat open in a window with no tab named' 'remove' ([ordered]@{ verb = (& $dr 14 'archive'); row = (Get-NvOverlayRemoveRow 14 'archive me'); files = @((Get-NvOverlayRemoveFile 14 'archive me')); registry = @((Get-NvOverlayRemoveEntry 14 5010)); code = $true })
    & $mc 'remove 17b: archive of a chat open in a terminal' 'remove' ([ordered]@{ verb = (& $dr 14 'archive'); row = (Get-NvOverlayRemoveRow 14 'archive me'); files = @((Get-NvOverlayRemoveFile 14 'archive me')); registry = @((Get-NvOverlayRemoveEntry 14 5010 'idle' 'cli')) })
    & $mc 'remove 18: archive where the archive already has it' 'remove' ([ordered]@{ verb = (& $dr 15 'archive'); row = (Get-NvOverlayRemoveRow 15); files = @((Get-NvOverlayRemoveFile 15)); dest = (& $sid 15) })
    & $mc 'remove 19: archive with some leftovers missing, some not, an item that cannot move' 'remove' ([ordered]@{ verb = (& $dr 16 'archive'); row = (Get-NvOverlayRemoveRow 16 'partly there'); files = @((Get-NvOverlayRemoveFile 16 'partly there' '{"slug":"p-plan"}'), (& $lf "home/projects/C--p-hc/$(& $sid 16)/subagents/a.jsonl" 'x'), (& $lf "home/file-history/$(& $sid 16)/v1" 'x'), (& $lf "home/todos/$(& $sid 16)-a.json" 'x'), (& $lf 'home/plans/p-plan.md' 'plan')) })
    & $mc 'remove 19b: archive, a transcript another process holds open' 'remove' ([ordered]@{ verb = (& $dr 16 'archive'); row = (Get-NvOverlayRemoveRow 16); files = @((Get-NvOverlayRemoveFile 16), (& $lf "home/tasks/$(& $sid 16)/t" 'x')); hold = "home/projects/C--p-hc/$(& $sid 16).jsonl" })
    & $mc 'remove 20: archive of a chat with no prompt in it' 'remove' ([ordered]@{ verb = (& $dr 17 'archive'); row = (Get-NvOverlayRemoveRow 17 'a title from the row'); files = @([ordered]@{ path = "home/projects/C--p-hc/$(& $sid 17).jsonl"; text = '{"type":"ai-title","sessionId":"x"}' + "`n" }); code = $true })
    & $mc 'remove 20b: delete of an empty transcript' 'remove' ([ordered]@{ verb = (& $dr 17); row = (Get-NvOverlayRemoveRow 17 'a title from the row'); files = @([ordered]@{ path = "home/projects/C--p-hc/$(& $sid 17).jsonl"; text = '' }) })
    & $mc 'remove 21: Korean titles, a long one, tabs, Code running' 'remove' ([ordered]@{ verb = (& $dr 18); row = (Get-NvOverlayRemoveRow 18 $longKo); files = @((Get-NvOverlayRemoveFile 18 $longKo)); tabs = @((Get-NvOverlayRemoveTabs 4100 @(, @(18, $ko, 'C:\p\hc')) $start)); hosts = @($hosts3[0]); code = $true })
    & $mc 'remove 21b: a title of the transcript renamed, Korean, archive' 'remove' ([ordered]@{ verb = (& $dr 19 'archive'); row = (Get-NvOverlayRemoveRow 19 $ko); files = @((Get-NvOverlayRemoveFile 19 'x' ('{"customTitle":"' + $ko + ' \"quoted\" name"}'))); code = $true })
    & $mc 'remove 21c: a title with a quote of its own, delete' 'remove' ([ordered]@{ verb = (& $dr 19); row = (Get-NvOverlayRemoveRow 19 'say "hi" and go'); files = @((Get-NvOverlayRemoveFile 19 'say \"hi\" and go')); code = $true })
    & $mc 'remove 22: a balloon text cut at 250 characters (a title of 40 and a long say never is, so the row title is the cut)' 'remove' ([ordered]@{ verb = (& $dr 20); row = (Get-NvOverlayRemoveRow 20 ('w' * 300)); files = @((Get-NvOverlayRemoveFile 20 ('w' * 300))); code = $true })
    # a label another chat shares: no window lists the chat, one shows its label
    $fork = 'Notification items on demo (fork)'
    $lab = 'Notification items on de' + [string][char]0x2026
    $lw = { param($p, $l) Get-NvOverlayRemoveTabs $p @() $start -Labels @($l) }
    $fk = { param($extra) $c = [ordered]@{ verb = (& $dr 21); row = (Get-NvOverlayRemoveRow 21 $fork); files = @((Get-NvOverlayRemoveFile 21 $fork)); tabs = @((& $lw 4100 $lab)); hosts = @($hosts3[0]); code = $true }; foreach ($k in $extra.Keys) { $c[$k] = $extra[$k] }; $c }
    & $mc 'remove 23: a shared label, one window, no answer: warned' 'remove' (& $fk @{})
    & $mc 'remove 23b: the window closed it' 'remove' (& $fk @{ acks = @([ordered]@{ pid = 4100; answer = 'closed' }) })
    & $mc 'remove 23c: the window has no tab of that chat' 'remove' (& $fk @{ acks = @([ordered]@{ pid = 4100; answer = 'none' }) })
    & $mc 'remove 23d: the window is unsure' 'remove' (& $fk @{ acks = @([ordered]@{ pid = 4100; answer = 'unsure' }) })
    & $mc 'remove 23e: the window says the chat works' 'remove' (& $fk @{ acks = @([ordered]@{ pid = 4100; answer = 'working' }) })
    & $mc 'remove 23f: an answer of an older request is none' 'remove' (& $fk @{ acks = @([ordered]@{ pid = 4100; answer = 'closed'; stale = $true }) })
    $two = @{ tabs = @((& $lw 4100 $lab), (& $lw 4200 $lab)); hosts = @($hosts3[0], $hosts3[1]) }
    & $mc 'remove 23g: two windows, one closed it, one did not answer' 'remove' (& $fk ($two + @{ acks = @([ordered]@{ pid = 4100; answer = 'closed' }) }))
    & $mc 'remove 23h: two windows, neither answers' 'remove' (& $fk $two)
    & $mc 'remove 23i: a short title, its own label, Code running' 'remove' ([ordered]@{ verb = (& $dr 22); row = (Get-NvOverlayRemoveRow 22 'T'); files = @((Get-NvOverlayRemoveFile 22 'T')); tabs = @((& $lw 4100 'T')); hosts = @($hosts3[0]); code = $true })
    & $mc 'remove 24: a window lists the chat, another shows the label: no ask' 'remove' (& $fk @{ tabs = @((Get-NvOverlayRemoveTabs 4100 @(, @(21, 'first', 'C:\p\hc')) $start), (& $lw 4200 $lab)); hosts = @($hosts3[0], $hosts3[1]) })
    $sh = Get-NvOverlayRemoveTabs 4100 @(, @(21, $lab, 'C:\p\hc')) $start -Labels @($lab)
    $sh.text = $sh.text.Replace('"front":false', '"front":false,"shared":true')
    & $mc 'remove 24a: a window lists the chat as shared: asked, as if it listed none' 'remove' (& $fk @{ tabs = @($sh); acks = @([ordered]@{ pid = 4100; answer = 'closed' }) })
    & $mc 'remove 24b: no window shows the label: no ask' 'remove' (& $fk @{ tabs = @((& $lw 4100 'something else')) })
    & $mc 'remove 24c: the window that shows the label is gone: its file removed, no ask' 'remove' (& $fk @{ hosts = @() })
    & $mc 'remove 25: archive of an idle chat that is not open, the window unsure' 'remove' (& $fk @{ verb = (& $dr 21 'archive'); acks = @([ordered]@{ pid = 4100; answer = 'unsure' }) })
    & $mc 'remove 25b: archive of a chat open in a window, only a label shown: refused, no ask' 'remove' (& $fk @{ verb = (& $dr 21 'archive'); registry = @((Get-NvOverlayRemoveEntry 21 5010)) })
} -Expect {
    param($In, $Name)
    $kind = [string]$In.kind
    if ($kind -eq 'deletable') { return [bool](Test-ChatOverlayRowDeletable ([pscustomobject]$In.row)) }
    if ($kind -eq 'label') { return [string](Get-ChatClaudeTabLabel ([string]$In.title)) }
    if ($kind -eq 'say') {
        $r = Get-ChatOverlayDeleteSay ([bool]$In.done) ([string]$In.say) -Archive:([bool]$In.archive) -Warn:([bool]$In.warn)
        return [ordered]@{ kind = [string]$r.Kind; text = [string]$r.Text; tone = [string]$r.Tone; keep = [int]$r.Keep }
    }
    $dir = Enter-NvData $Name
    $real = (Get-NvHas $In 'real') -and $In.real
    Set-NvOverlayRemoveFiles $In $dir
    $sidOf = { param($n) Get-NvOverlayRemoveSid ([int]$n) }
    switch ($kind) {
        'leftovers' {
            $file = Get-Item -LiteralPath (Join-Path $dir ('home\projects\C--p-hc\' + (& $sidOf $In.n) + '.jsonl'))
            return (Invoke-NvOverlayRemoveRun $In $dir {
                    [ordered]@{ items = (ConvertTo-NvOverlayRemoveNorm @(Get-ClaudeLeftovers $file) $dir) }
                })
        }
        'closetabs' {
            $file = Get-Item -LiteralPath (Join-Path $dir ('home\projects\C--p-hc\' + (& $sidOf $In.n) + '.jsonl'))
            return (Invoke-NvOverlayRemoveRun $In $dir {
                    Use-NvOverlayRemoveClock $false {
                        $hit = [pscustomobject]@{ Provider = 'claude'; File = $file; Record = [pscustomobject]@{ Id = (& $sidOf $In.n); Title = [string]$In.title } }
                        $tabs = @(Get-ChatCloseTabs $hit -ConfigHome (Join-Path $dir 'home'))
                        $left = @(if (Test-Path -LiteralPath (Join-Path $dir 'open-tabs')) { Get-ChildItem -LiteralPath (Join-Path $dir 'open-tabs') -File | ForEach-Object { $_.Name } })
                        [ordered]@{ tabs = (ConvertTo-NvOverlayRemoveNorm $tabs $dir); left = @($left | Sort-Object { $_.ToLowerInvariant() }) }
                    }
                })
        }
        'reload' {
            if ((Get-NvHas $In 'raw') -and $In.raw) { [IO.File]::WriteAllText((Join-Path $dir 'reload-request'), [string]$In.raw) }
            return (Invoke-NvOverlayRemoveRun $In $dir {
                    Use-NvOverlayRemoveClock $real {
                        $ct = @(if (Get-NvHas $In 'closeTabs') { foreach ($c in @($In.closeTabs)) { $o = [ordered]@{}; foreach ($p in $c.PSObject.Properties) { $o[$p.Name] = $p.Value }; $o } })
                        Write-ChatReloadRequest -Title ([string]$In.title) -Cwd ([string]$In.cwd) -Kind ([string]$In.rkind) -Busy ([bool]$In.busy) -CloseTabs $ct
                        Get-NvOverlayRemoveReload $dir
                    }
                })
        }
        'index' {
            if ($null -ne $In.text) { [IO.File]::WriteAllBytes((Join-Path $dir 'chat-index.csv'), $script:NvUtf8.GetBytes(([string]$In.text).Replace('{D}', $dir))) }
            $p = Join-Path $dir ('home\projects\C--p-hc\' + (& $sidOf $In.n) + '.jsonl')
            if ((Get-NvHas $In 'upper') -and $In.upper) { $p = $p.ToUpperInvariant() }
            $before = if (Test-Path -LiteralPath (Join-Path $dir 'chat-index.csv')) { [IO.File]::ReadAllBytes((Join-Path $dir 'chat-index.csv')) } else { $null }
            $script:ChatIndexStamp = $null
            $path = Join-Path $dir ('home\projects\C--p-hc\' + (& $sidOf $In.n) + '.jsonl')
            Remove-ChatIndexRow $path
            $after = if (Test-Path -LiteralPath (Join-Path $dir 'chat-index.csv')) { [IO.File]::ReadAllBytes((Join-Path $dir 'chat-index.csv')) } else { $null }
            $same = if ($null -eq $before) { $null -eq $after } else { $null -ne $after -and (ConvertTo-NvHex $before) -ceq (ConvertTo-NvHex $after) }
            return [ordered]@{ same = [bool]$same; rows = (Get-NvOverlayRemoveIndex $dir) }
        }
        'remove' {
            $row = $In.row
            $a = [ordered]@{ verb = [string]$In.verb; row = $row; claudeHome = (Join-Path $dir 'home') }
            $args2 = (ConvertTo-Json -InputObject $a -Depth 6 -Compress) | ConvertFrom-Json
            $op = ([string]$In.verb).Split(' ')[0]
            return (Invoke-NvOverlayRemoveRun $In $dir {
                    Use-NvOverlayRemoveClock $real {
                        $r = Invoke-ChatOverlayActStep $op $args2
                        $arch = Join-Path $dir 'archive\claude'
                        $man = $null
                        if (Test-Path -LiteralPath $arch) {
                            foreach ($d in @(Get-ChildItem -LiteralPath $arch -Directory)) {
                                $mf = Join-Path $d.FullName 'manifest.json'
                                if (Test-Path -LiteralPath $mf) {
                                    $m = Read-NvJson ([IO.File]::ReadAllText($mf))
                                    $man = ConvertTo-NvOverlayRemoveNorm $m $dir
                                }
                            }
                        }
                        $tomb = @(foreach ($l in @(Get-NvOverlayRemoveLines (Join-Path $dir 'rewritten.txt'))) {
                                $x = $l.TrimEnd("`r").Split("`t", 2)
                                if ($x.Count -eq 2) { '<o>' + "`t" + (ConvertTo-NvOverlayRemoveNorm $x[1] $dir) }
                            })
                        $jobsLog = @(foreach ($l in @(Get-NvOverlayRemoveLines (Join-Path $dir 'logs\jobs.log'))) { ($l -split '  ', 2)[1] })
                        [ordered]@{
                            done     = [bool]$r.done
                            say      = (ConvertTo-NvOverlayRemoveNorm @($r.say) $dir)
                            files    = (Get-NvOverlayRemoveTree $dir)
                            tomb     = $tomb
                            index    = (Get-NvOverlayRemoveIndex $dir)
                            jobsLog  = $jobsLog
                            asked    = $(if ($script:NvOverlayRemoveAsked) {
                                    $q = [ordered]@{}
                                    foreach ($p in $script:NvOverlayRemoveAsked.PSObject.Properties) { $q[$p.Name] = if ($p.Name -eq 'id') { '<guid>' } else { $p.Value } }
                                    $q['hostPids'] = [object[]]@($q['hostPids'] | ForEach-Object { [int]$_ })
                                    $nq = ConvertTo-NvOverlayRemoveNorm $q $dir
                                    # the pids stay a list of one
                                    $nq['hostPids'] = $q['hostPids']
                                    $nq
                                }
                                else { $null })
                            reload   = (Get-NvOverlayRemoveReload $dir)
                            manifest = $man
                            log      = @($script:NvOverlayRemoveLog | ForEach-Object { [ordered]@{ text = [string]$_.text; always = [bool]$_.always } })
                        }
                    }
                })
        }
    }
}
