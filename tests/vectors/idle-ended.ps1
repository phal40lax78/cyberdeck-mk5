# tests/vectors/idle-ended.ps1: native/vectors/idle-ended.json, the note that
# a window's idle process of a chat was ended: Add-ChatIdleEnded
# (src/host-work.ps1) over a data/ of the case's own (Enter-NvData), as
# native/crates/chatq-core/src/live/idleended.rs ports it. Read by
# native/crates/chatq-core/tests/idle_ended_vectors.rs, which compares the
# file's text exactly, Windows PowerShell 5.1's: pwsh 7 reads a kept note's
# dates as dates and writes them back in another shape (expectByEdition),
# which the port does not copy.
#
# input: sid, hostPid, hostStart (an 'o' stamp, null, or 'min' for
# [datetime]::MinValue) and now are Add-ChatIdleEnded's own; table the
# processes that run, each { pid, start } (Get-ChatIdleEndedHosts through
# ChatProcessTableSeam, which answers the whole table; a start null is one
# that cannot be read) - never empty, as an empty seam answers $null, which
# Get-ChatProcessTable reads as no table at all; file the text data/idle-ended.json
# holds before the call, or fill, { count; host; at }, count notes
# s000.. of that host and time; noData with no data/ folder; lock with
# data/idle-ended.lock held by another handle. The answer is the file's text
# after the call, null where there is none.
#
# Use-NvClock is not set for the lock case: Open-ChatqLock's 3 s wait reads
# Get-Date, and under a fixed clock a lock held would be waited for forever.

function Get-NvIdleEndedFill($Fill) {
    # the notes of a fill, as compact JSON a writer would have made
    $notes = for ($i = 0; $i -lt [int]$Fill.count; $i++) {
        '{"sessionId":"s' + $i.ToString('000', $script:NvInv) + '","hostPid":' + [int]$Fill.host + ',"hostStart":null,"at":"' + [string]$Fill.at + '"}'
    }
    return '{"notes":[' + (@($notes) -join ',') + ']}'
}

function Invoke-NvIdleEnded($In, [string]$Name) {
    $data = Enter-NvData $Name
    $wasT = $script:ChatProcessTableSeam
    $held = $null
    try {
        $script:IdleEndedProcs = @(foreach ($x in @($In.table)) {
                if ($null -eq $x) { continue }
                # local, as ChatProcTable's DateTime.FromFileTime gives it
                $start = if ($x.start) { [datetime]::Parse([string]$x.start, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime() } else { $null }
                [pscustomobject]@{ ProcessId = [int]$x.pid; ParentProcessId = 0; Name = 'Code'; CreationDate = $start }
            })
        $script:ChatProcessTableSeam = { return @($script:IdleEndedProcs) }
        $path = $script:ChatIdleEndedPath
        $text = if (Get-NvHas $In 'fill') { Get-NvIdleEndedFill $In.fill } elseif (Get-NvHas $In 'file') { [string]$In.file } else { $null }
        if ($null -ne $text) { [IO.File]::WriteAllText($path, $text, $script:NvUtf8) }
        if (Get-NvHas $In 'noData') { Remove-Item -LiteralPath $data -Recurse -Force }
        $hs = if ($null -eq $In.hostStart) { $null } elseif ([string]$In.hostStart -ceq 'min') { [datetime]::MinValue } else { [datetime]::Parse([string]$In.hostStart, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime() }
        $now = [datetime]::Parse([string]$In.now, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
        if (Get-NvHas $In 'lock') {
            $held = [System.IO.File]::Open((Join-Path $data 'idle-ended.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
            Add-ChatIdleEnded -SessionId ([string]$In.sid) -HostPid ([int]$In.hostPid) -HostStart $hs -Now $now
        }
        else {
            Use-NvClock ([string]$In.now) { Add-ChatIdleEnded -SessionId ([string]$In.sid) -HostPid ([int]$In.hostPid) -HostStart $hs -Now $now }
        }
        $after = if (Test-Path -LiteralPath $path) { [IO.File]::ReadAllText($path, $script:NvUtf8) } else { $null }
        return [ordered]@{ file = $after }
    }
    finally {
        if ($held) { $held.Dispose() }
        $script:ChatProcessTableSeam = $wasT
    }
}

Register-NvVector -Name 'idle-ended' -About 'Add-ChatIdleEnded (src/host-work.ps1): the text of data/idle-ended.json after a call, over the file and the process table the case gives; Windows PowerShell 5.1 and pwsh 7 write a kept note''s dates in their own shapes' -Cases {
    $now = '2026-03-01T12:00:00.0000000Z'
    $hs = '2026-03-01T08:00:00.0000000Z'
    $fresh = '2026-02-28T12:00:00.0000000Z'
    # a note as a writer would have made it, compact
    $N = { param($sid, $procId, $start, $at)
        '{"sessionId":"' + $sid + '","hostPid":' + $procId + ',"hostStart":' + $(if ($null -eq $start) { 'null' } else { '"' + $start + '"' }) + ',"at":"' + $at + '"}' }
    $F = { param($notes) '{"notes":[' + (@($notes) -join ',') + ']}' }
    $T = { param($procId, $start = $null) [ordered]@{ pid = $procId; start = $start } }
    # a case; the table is never empty, so a pid that is not in it is one that is gone
    $C = { param($name, $sid, $procId, $start, $table, $more = @{})
        $i = [ordered]@{ sid = $sid; hostPid = $procId; hostStart = $start; now = $now; table = @($table) }
        foreach ($k in @($more.Keys | Sort-Object)) { $i[$k] = $more[$k] }
        [ordered]@{ name = $name; input = $i } }
    $other = & $T 9999 '2026-01-01T00:00:00.0000000Z'
    $h = & $T 4242 $hs
    $h5 = & $T 5555

    & $C 'the first note, with no file' 'abc' 4242 $hs @($h)
    & $C 'the first note of a host with no start' 'abc' 4242 $null @($h)
    & $C 'a start of MinValue is written as null' 'abc' 4242 'min' @($h)
    & $C 'the same chat in the same window replaced, though its sid differs in case; another window of it, and another chat of this window, kept' 'aBC' 4242 $hs @($h, $h5) @{ file = (& $F @((& $N 'ABC' 4242 $hs $fresh), (& $N 'abc' 5555 $null $fresh), (& $N 'other' 4242 $hs $fresh))) }
    & $C 'an empty sid writes nothing' '' 4242 $hs @($h) @{ file = (& $F @((& $N 'keep' 4242 $hs $fresh))) }
    & $C 'a host pid of 0 writes nothing' 'abc' 0 $hs @($h) @{ file = (& $F @((& $N 'keep' 4242 $hs $fresh))) }
    & $C 'a host pid of -1 writes nothing' 'abc' (-1) $hs @($h) @{ file = (& $F @((& $N 'keep' 4242 $hs $fresh))) }
    & $C 'a note of 7 days exactly is kept, one a second older and one with no at or an at that is no date are not' 'abc' 4242 $hs @($h5) @{ file = '{"notes":[' + ((& $N 'edge' 5555 $null '2026-02-22T12:00:00.0000000Z'), (& $N 'old' 5555 $null '2026-02-22T11:59:59.0000000Z'), '{"sessionId":"noat","hostPid":5555,"hostStart":null}', (& $N 'garbage' 5555 $null 'not a date'), (& $N 'young' 5555 $null '2026-02-25T12:00:00.0000000Z') -join ',') + ']}' }
    & $C 'a note whose host is not in the table is dropped' 'abc' 4242 $hs @($h, $h5) @{ file = (& $F @((& $N 'gone' 6666 $null $fresh), (& $N 'here' 5555 $null $fresh))) }
    & $C 'a host started 4 s from the note is another process, 3 s and 2 s are the same, and a start missing on the note or on the table row goes by the pid' 'abc' 4242 $hs @(
        $h, (& $T 7001 '2026-03-01T08:00:04.0000000Z'), (& $T 7002 '2026-03-01T08:00:02.0000000Z'), (& $T 7003 '2026-03-01T08:00:03.0000000Z'),
        (& $T 7004 '2026-03-01T08:00:00.0000000Z'), (& $T 7005), (& $T 7006 '2026-03-01T07:59:56.0000000Z'), (& $T 7007 '2026-03-01T07:59:57.0000000Z')) @{
        file = (& $F @((& $N 'p4' 7001 $hs $fresh), (& $N 'p2' 7002 $hs $fresh), (& $N 'p3' 7003 $hs $fresh), (& $N 'pn' 7004 $null $fresh), (& $N 'pt' 7005 $hs $fresh), (& $N 'm4' 7006 $hs $fresh), (& $N 'm3' 7007 $hs $fresh)))
    }
    & $C 'a note with no sessionId, an empty one, or a hostPid of 0 is dropped on read; a hostPid as text is read as a number' 'abc' 4242 $hs @($h5) @{
        file = '{"notes":[{"hostPid":5555,"at":"' + $fresh + '"},{"sessionId":"","hostPid":5555,"at":"' + $fresh + '"},{"sessionId":"z","hostPid":0,"at":"' + $fresh + '"},{"sessionId":"t","hostPid":"5555","hostStart":null,"at":"' + $fresh + '"},7,null]}'
    }
    & $C 'a file led by a byte-order mark is read' 'abc' 4242 $hs @($h5) @{ file = (U '\ufeff') + (& $F @((& $N 'bom' 5555 $null $fresh))) }
    & $C 'a file that is not JSON is started over' 'abc' 4242 $hs @($h5) @{ file = '{"notes":[{"sessionId":' }
    & $C 'a file that is a list is started over' 'abc' 4242 $hs @($h5) @{ file = '[1,2]' }
    & $C 'notes that is one object is a list of one' 'abc' 4242 $hs @($h5) @{ file = '{"notes":' + (& $N 'one' 5555 $null $fresh) + '}' }
    & $C 'an unknown field, another order of keys, text PowerShell escapes and text past ASCII on a kept note survive' 'abc' 4242 $hs @($h5) @{
        file = '{"notes":[{"hostPid":5555,"extra":{"a":[1,2.5,null],"c":{"b":true}},"sessionId":"keep","at":"' + $fresh + '","hostStart":null,"say":"<b>&''q'' \"x\" \\ ' + (U '\u00e9\u0085\u2028 \ud55c\ud83d\ude00') + '","n":1}]}'
    }
    & $C 'the dates of a kept note are read, and written back by Windows PowerShell as they were' 'abc' 4242 $hs @($h, (& $T 5555 '2026-02-28T10:00:00.0000000Z')) @{
        file = (& $F @((& $N 'dates' 5555 '2026-02-28T19:00:00.0000000+09:00' '2026-02-28T21:00:00.123+09:00'), (& $N 'utc' 5555 '2026-02-28T10:00:00Z' '2026-02-28T11:30:00.0000000Z')))
    }
    & $C 'only the newest 200 are kept' 'abc' 4242 $hs @($h5) @{ fill = [ordered]@{ count = 205; host = 5555; at = $fresh } }
    & $C 'the data folder is made' 'abc' 4242 $hs @($h) @{ noData = $true }
    & $C 'a lock held by another handle for 3 s: nothing is written' 'abc' 4242 $hs @($h5) @{ lock = $true; file = (& $F @((& $N 'keep' 5555 $null $fresh))) }
} -Expect {
    param($In, $Name)
    Use-NvTimeZone 'Korea Standard Time' { $script:IdleEndedOut = Invoke-NvIdleEnded $In $Name }
    $r = $script:IdleEndedOut
    $script:IdleEndedOut = $null
    return $r
}
