# tests/vectors/usage-history.ps1: native/vectors/usage-history.json (native/SPEC.md 6.1).
# The per-day token sum: the real Get-ChatUsageHistory (src/chatrm.ps1) over fake
# Claude project folders, and Format-ChatUsageCount beside it. Rust:
# native/crates/chatq-core/src/usagehist.rs, run by tests/usage_history.rs.
#
# Korea Standard Time (+9), now 2026-10-20T03:00:00Z (12:00 on the 20th).
# A file is {path, text | lines, bom, mtime}, written as overlay-usage-files.ps1
# writes them (Write-NvOverlayUsageFiles): '@/x' in a path is <data>\x, lines are
# joined with LF and end with one, a line '@pad:N' is a record N characters of
# padding, mtime is a UTC stamp. Every file here has an mtime: a file's real
# write time would make the case differ from run to run.
#
# The model, the 1-hour part of a cache write and the leaf of a cwd that
# Split-Path cannot give are not in the answers: usagehist.rs unit-tests the
# first two, and the third is no case (it asks the process's own folder).
# -> history: the rows, [{Key, Input, Output, CacheWrite, CacheRead, Turns}], or
# {error: true} where Get-ChatUsageHistory throws (this runs under
# $ErrorActionPreference Stop); count: Format-ChatUsageCount's text, or a list
# of them for a range.

function New-NvUhRec {
    # an assistant record as Claude Code writes it, one compact line. $Msg and
    # $Req are the ids ($null leaves the member out), $Tok the input, output,
    # cache write and cache read counts, $Mod a block that changes the record
    # (a [ordered] dictionary) before it is written
    param([string]$At, $Msg = $null, $Req = $null, $Tok = @(0, 0, 0, 0), [string]$Model = 'claude-opus-5', [string]$Cwd = 'C:\work\projA', [switch]$NoCwd, [switch]$Side, [scriptblock]$Mod)
    $r = [ordered]@{ type = 'assistant'; isSidechain = [bool]$Side }
    if ($null -ne $Req) { $r['requestId'] = $Req }
    if ($At) { $r['timestamp'] = $At }
    if (-not $NoCwd) { $r['cwd'] = $Cwd }
    $m = [ordered]@{}
    if ($null -ne $Msg) { $m['id'] = $Msg }
    if ($Model) { $m['model'] = $Model }
    $m['role'] = 'assistant'
    $m['content'] = @([ordered]@{ type = 'text'; text = 'x' })
    $m['usage'] = [ordered]@{ input_tokens = [int64]$Tok[0]; output_tokens = [int64]$Tok[1]; cache_creation_input_tokens = [int64]$Tok[2]; cache_read_input_tokens = [int64]$Tok[3] }
    $r['message'] = $m
    if ($Mod) { & $Mod $r }
    # PowerShell dictionaries ignore case, so a twin key is written under a stand-in name
    return (ConvertTo-NvJson $r -Compress).Replace('"A_TWIN":', '"A":')
}

function New-NvUhFile {
    # a file of a case: lines (a list) or text, written at $Mtime
    param([string]$Path, $Lines = $null, $Text = $null, [string]$Mtime = '2026-10-20T03:00:00Z', [switch]$Bom)
    $f = [ordered]@{ path = $Path }
    if ($null -ne $Text) { $f['text'] = [string]$Text } else { $f['lines'] = @($Lines) }
    if ($Bom) { $f['bom'] = $true }
    $f['mtime'] = $Mtime
    return $f
}

function New-NvUhCase {
    # one history case; $More holds days, byProject, allProjects, cwd, root, dirs
    param([string]$Name, $Files, $More = @{})
    $in = [ordered]@{ do = 'history'; files = @($Files); days = 7; byProject = $false; allProjects = $false; cwd = 'C:\work\projA'; root = '@/claude/projects'; dirs = @() }
    foreach ($k in $More.Keys) { $in[$k] = $More[$k] }
    return [ordered]@{ name = $Name; input = $in }
}

Register-NvVector -Name 'usage-history' -About 'Get-ChatUsageHistory (src/chatrm.ps1) over fake Claude project folders, and Format-ChatUsageCount, golden. history: files written (a file is {path, text | lines, bom, mtime}; @/x is <data>\x, lines end with LF each, @pad:N is a padding record N characters long, mtime a UTC stamp), dirs made, then Get-ChatUsageHistory of days, byProject, allProjects, cwd and root with now 2026-10-20T03:00:00Z (12:00 in Korea) -> [{Key, Input, Output, CacheWrite, CacheRead, Turns}] in the order returned, or {error: true} where it throws (the vector runs under ErrorActionPreference Stop). count: Format-ChatUsageCount of n, or of every from, from + step, ... to of a range. Korea Standard Time; the order of the files a folder gives is each PowerShell''s own, so a case whose answer depends on it has an answer for each.' -Cases {
    $A = '@/claude/projects/C--work-projA'
    $M = '@/claude/projects/C--work-projA-Mobile'
    $U = '@/claude/projects/C--work-projU'
    $now = '2026-10-20T03:00:00.000Z'
    $h = { param($n, $files, $more = @{}) New-NvUhCase $n $files $more }
    $f = { param($p, $lines, $mt = '2026-10-20T03:00:00Z') New-NvUhFile -Path $p -Lines $lines -Mtime $mt }
    $ft = { param($p, $text, $mt = '2026-10-20T03:00:00Z') New-NvUhFile -Path $p -Text $text -Mtime $mt }
    # a record of project A at $at with ids $m and $r and the tokens $t
    $r = { param($at, $m, $r, $t = @(1, 2, 3, 4), $mod = $null) if ($mod) { New-NvUhRec -At $at -Msg $m -Req $r -Tok $t -Mod $mod } else { New-NvUhRec -At $at -Msg $m -Req $r -Tok $t } }

    # --- the existing self-test (tests/sections/usage.ps1, chatusage), on the pinned day -------------
    $user = '{"type":"user","timestamp":"2026-10-20T03:00:00.000Z","cwd":"C:\\work\\projA","note":"usage","who":"assistant","message":{"role":"user","content":"x"}}'
    $msg1 = & $r '2026-10-20T03:00:00.000Z' 'msg_1' 'req_1' @(100, 50, 1000, 2000)
    $fx1 = @(
        (& $f "$A/chat1.jsonl" @($user, $msg1, $msg1,
                (& $r '2026-10-20T03:05:00.000Z' 'msg_2' 'req_2' @(10, 5, 0, 0)),
                (& $r '2026-10-19T03:00:00.000Z' 'msg_3' 'req_3' @(200, 100, 0, 5000)),
                (& $r '2026-10-20T03:00:00.000Z' 'msg_x' 'req_x' @(0, 0, 0, 0) -mod { param($o) $o['message']['model'] = '<synthetic>' }),
                (& $r '2026-10-10T03:00:00.000Z' 'msg_7' 'req_7' @(9000, 9000, 9000, 9000)))),
        (& $f "$A/chat1/subagents/agent-1.jsonl" @((New-NvUhRec -At '2026-10-20T03:09:00.000Z' -Msg 'msg_4' -Req 'req_4' -Tok @(1, 2, 3, 4) -Side))),
        (& $f "$A/old.jsonl" @((& $r '2026-09-30T03:00:00.000Z' 'msg_6' 'req_6' @(800000, 1, 1, 1))) '2026-09-30T03:00:00Z'),
        (& $f "$M/chat2.jsonl" @((New-NvUhRec -At '2026-10-20T03:01:00.000Z' -Msg 'msg_5' -Req 'req_5' -Tok @(1000, 500, 0, 0) -Cwd 'C:\work\projA-Mobile')))
    )
    & $h 't1-t3: seven days of this project, oldest day first' $fx1
    & $h 't4: thirty days of this project' $fx1 @{ days = 30 }
    & $h 't5, t12: seven days of every project' $fx1 @{ allProjects = $true }
    & $h 't6: seven days by project, the larger total first' $fx1 @{ allProjects = $true; byProject = $true }
    & $h 't7: by project, a cwd no folder knows gets every project' $fx1 @{ byProject = $true; cwd = 'C:\work\nowhere' }
    & $h 't8: a root that is not there' $fx1 @{ root = '@/claude/missing' }
    $fx2 = @(
        (& $f "$U/stale.jsonl" @((New-NvUhRec -At $now -Msg 'msg_s' -Req 'req_s' -Tok @(700000, 1, 1, 1) -Cwd 'C:\work\projU')) '2026-09-30T03:00:00Z'),
        (& $f "$U/fresh.jsonl" @(
                (New-NvUhRec -At '2026-10-20T03:02:00.000Z' -Msg 'msg_c' -Req 'req_c' -Tok @(30, 40, 50, 60) -Cwd 'C:\work\projU' -Mod { param($o) $o['message']['zz'] = [ordered]@{ a = 1; A_TWIN = 2 } }),
                (New-NvUhRec -At '2026-10-19T03:00:00.000Z' -Msg 'msg_y' -Req 'req_y' -Tok @(5, 5, 5, 5) -Cwd 'C:\work\projU')))
    )
    & $h 't13, t14: a stale file is not opened; a tool input keyed a and A counts' $fx2 @{ cwd = 'C:\work\projU' }
    & $h 't15: one day' $fx2 @{ cwd = 'C:\work\projU'; days = 1 }

    # --- one message more than once, and the order the files come in -----------------------------------
    & $h 'a message twice in one file: the first copy counts' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)), (& $r $now 'msg_1' 'req_1' @(99, 9, 0, 0))))
    & $h 'a message in two files: a.jsonl before b.jsonl' @(
        (& $f "$A/b.jsonl" @((& $r $now 'msg_1' 'req_1' @(99, 9, 0, 0)))),
        (& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)))))
    $dupA = & $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)
    $dupB = & $r $now 'msg_1' 'req_1' @(20, 2, 0, 0)
    $dupX = & $r $now 'msg_1' 'req_1' @(30, 3, 0, 0)
    & $h 'a message in a.jsonl, b.jsonl and a/subagents/x.jsonl' @(
        (& $f "$A/a/subagents/x.jsonl" @($dupX)), (& $f "$A/b.jsonl" @($dupB)), (& $f "$A/a.jsonl" @($dupA)))
    & $h 'a message in b.jsonl and a/subagents/x.jsonl: files before folders' @(
        (& $f "$A/a/subagents/x.jsonl" @($dupX)), (& $f "$A/b.jsonl" @($dupB)))
    & $h 'a message in a/x.jsonl and c/x.jsonl: folders in name order' @(
        (& $f "$A/c/x.jsonl" @($dupX)), (& $f "$A/a/x.jsonl" @($dupA)))
    & $h 'a message in Z/x.jsonl and b/x.jsonl: folders by name, case aside' @(
        (& $f "$A/Z/x.jsonl" @($dupX)), (& $f "$A/b/x.jsonl" @($dupB)))
    & $h 'a message in B.jsonl and a.jsonl: files by name, case aside' @(
        (& $f "$A/B.jsonl" @($dupB)), (& $f "$A/a.jsonl" @($dupA)))
    & $h 'a message in 10.jsonl and 9.jsonl: by character, not number' @(
        (& $f "$A/9.jsonl" @($dupB)), (& $f "$A/10.jsonl" @($dupA)))
    & $h 'a message in a/subagents/b.jsonl and a/subagents/x.jsonl' @(
        (& $f "$A/a/subagents/x.jsonl" @($dupX)), (& $f "$A/a/subagents/b.jsonl" @($dupB)))
    & $h 'a message in a/y.jsonl and a/subagents/b.jsonl: files before folders, one level down' @(
        (& $f "$A/a/subagents/b.jsonl" @($dupB)), (& $f "$A/a/y.jsonl" @($dupA)))
    & $h 'a message in a_2.jsonl and a-1.jsonl' @(
        (& $f "$A/a_2.jsonl" @($dupB)), (& $f "$A/a-1.jsonl" @($dupA)))
    & $h 'a message in a-1.jsonl and a.jsonl' @(
        (& $f "$A/a.jsonl" @($dupB)), (& $f "$A/a-1.jsonl" @($dupA)))
    & $h 'a message in _u.jsonl and z.jsonl' @(
        (& $f "$A/z.jsonl" @($dupB)), (& $f "$A/_u.jsonl" @($dupA)))
    & $h 'a message in two projects: the first folder by name' @(
        (& $f '@/claude/projects/C--work-Zeta/x.jsonl' @($dupX)), (& $f '@/claude/projects/C--work-alpha/x.jsonl' @($dupA))) @{ allProjects = $true }
    & $h 'a message in a project and its longer-named sibling' @(
        (& $f "$M/x.jsonl" @($dupX)), (& $f "$A/x.jsonl" @($dupA))) @{ allProjects = $true }
    & $h 'the same message id under two request ids: both count' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)), (& $r $now 'msg_1' 'req_2' @(20, 2, 0, 0))))
    & $h 'two copies with a message id and no request id: once' @(& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Tok @(10, 1, 0, 0)), (New-NvUhRec -At $now -Msg 'msg_1' -Tok @(99, 9, 0, 0))))
    & $h 'two copies with a request id and no message id: once' @(& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Req 'req_1' -Tok @(10, 1, 0, 0)), (New-NvUhRec -At $now -Req 'req_1' -Tok @(99, 9, 0, 0))))
    & $h 'two copies with neither id: both count' @(& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Tok @(10, 1, 0, 0)), (New-NvUhRec -At $now -Tok @(10, 1, 0, 0))))
    & $h 'an id as message and as request are two keys' @(& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'x' -Tok @(10, 1, 0, 0)), (New-NvUhRec -At $now -Req 'x' -Tok @(20, 2, 0, 0))))
    # pwsh 7 makes a date of an id shaped like one, so two spellings of an instant are one id there
    & $h 'a message id that is a date, spelled two ways' @(& $f "$A/a.jsonl" @((& $r $now '2026-10-20T01:00:00Z' 'req_1' @(10, 1, 0, 0)), (& $r $now '2026-10-20T01:00:00.0Z' 'req_1' @(99, 9, 0, 0))))
    & $h 'empty ids are no ids: both count' @(& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg '' -Req '' -Tok @(10, 1, 0, 0)), (New-NvUhRec -At $now -Msg '' -Req '' -Tok @(10, 1, 0, 0))))
    & $h 'ids in another letter case are other ids' @(& $f "$A/a.jsonl" @((& $r $now 'msg_A' 'req_1' @(10, 1, 0, 0)), (& $r $now 'msg_a' 'req_1' @(20, 2, 0, 0))))
    & $h 'the first copy decides the day' @(& $f "$A/a.jsonl" @((& $r '2026-10-19T03:00:00.000Z' 'msg_1' 'req_1' @(10, 1, 0, 0)), (& $r $now 'msg_1' 'req_1' @(99, 9, 0, 0))))
    & $h 'a first copy before the window does not take the key' @(& $f "$A/a.jsonl" @((& $r '2026-10-01T03:00:00.000Z' 'msg_1' 'req_1' @(10, 1, 0, 0)), (& $r $now 'msg_1' 'req_1' @(99, 9, 0, 0))))
    & $h 'a first copy with no time does not take the key' @(& $f "$A/a.jsonl" @((& $r '' 'msg_1' 'req_1' @(10, 1, 0, 0)), (& $r $now 'msg_1' 'req_1' @(99, 9, 0, 0))))

    # --- what is not a turn --------------------------------------------------------------------------------
    $syn = { param($o) $o['message']['model'] = '<SYNTHETIC>' }
    & $h 'a synthetic model in other letters is left out' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) $syn)))
    & $h 'a synthetic copy ahead of a real one with the same key' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(0, 0, 0, 0) $syn), (& $r $now 'msg_1' 'req_1' @(99, 9, 0, 0))))
    & $h 'a real message ahead of a synthetic copy' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(99, 9, 0, 0)), (& $r $now 'msg_1' 'req_1' @(0, 0, 0, 0) $syn)))
    & $h 'a record with no model counts' @(& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0) -Model '')))
    & $h 'a user line that holds the two words' @(& $f "$A/a.jsonl" @($user))
    & $h 'a type in other letters is the same type' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['type'] = 'Assistant' })))
    & $h 'a record of another type that holds a usage' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['type'] = 'summary' })))
    & $h 'an assistant with no usage member is not seen' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['message'].Remove('usage') })))
    & $h 'a usage that is null' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['message']['usage'] = $null })))
    & $h 'a usage that is an empty object: a turn of zeros' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['message']['usage'] = [ordered]@{} })))
    & $h 'a usage with figures missing: the rest count' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['message']['usage'] = [ordered]@{ output_tokens = 7; cache_read_input_tokens = 9; service_tier = 'standard' } })))
    & $h 'a usage with its figures in other letters' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['message']['usage'] = [ordered]@{ Input_Tokens = 7; OUTPUT_TOKENS = 8 } })))
    & $h 'a usage that is zero' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['message']['usage'] = 0 })))
    & $h 'a usage that is text: a turn of zeros' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['message']['usage'] = 'lots' })))
    & $h 'a message that is null' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['message'] = $null; $o['usage'] = 'x' })))
    & $h 'a usage beside the message, not in it' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['usage'] = $o['message']['usage']; $o['message'].Remove('usage') })))
    & $h 'a record that is a list of one' @(& $f "$A/a.jsonl" @('[' + (& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)) + ']'))
    & $h 'extra figures are not read' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 4, 0) { param($o) $o['message']['usage']['cache_creation'] = [ordered]@{ ephemeral_5m_input_tokens = 1; ephemeral_1h_input_tokens = 3 }; $o['message']['usage']['server_tool_use'] = [ordered]@{ web_search_requests = 5 } })))

    # --- a token that is no plain integer --------------------------------------------------------------------
    $tok = { param($n, $v) & $h "a token that is $n" @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) ([scriptblock]::Create('param($o) $o[''message''][''usage''][''input_tokens''] = ' + $v))))) }
    & $tok 'a numeric string' "'12'"
    & $tok 'a numeric string with spaces' "' 7 '"
    & $tok 'a string in hex' "'0x10'"
    & $tok 'a string with an exponent' "'1e3'"
    & $tok 'an empty string' "''"
    & $tok 'text' "'lots'"
    & $tok 'a fraction that rounds down' '2.4'
    & $tok 'a half that rounds to even, down' '2.5'
    & $tok 'a half that rounds to even, up' '3.5'
    & $tok 'a negative fraction' '-1.5'
    & $tok 'a number in exponent form' '[double]1e3'
    & $tok 'true' '$true'
    & $tok 'null' '$null'
    & $tok 'negative' '-5'
    & $tok 'past an Int64' '1e30'
    & $tok 'a list' '@(1, 2)'
    & $tok 'an object' '[ordered]@{ a = 1 }'
    & $tok 'the largest Int64' '[int64]::MaxValue'
    & $h 'a token that is text, in a line that is read by the fallback' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['zz'] = [ordered]@{ a = 1; A_TWIN = 2 }; $o['message']['usage']['input_tokens'] = 'lots' })))

    # --- when a record is ---------------------------------------------------------------------------------------
    $at = { param($n, $stamp, $more = @{}) & $h "a time that is $n" @(& $f "$A/a.jsonl" @((New-NvUhRec -At $stamp -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0)))) $more }
    & $h 'a time missing' @(& $f "$A/a.jsonl" @((New-NvUhRec -At '' -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0))))
    $nots = { param($o) $o['timestamp'] = '' }
    & $h 'a time that is empty' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) $nots)))
    & $at 'not a time' 'soon'
    & $at 'a date alone' '2026-10-20'
    & $at 'without the T' '2026-10-20 03:00:00'
    & $at 'a time with an offset, +09:00' '2026-10-20T12:00:00.000+09:00'
    & $at 'a time with an offset, -05:00' '2026-10-19T22:00:00.000-05:00'
    & $at 'an offset that crosses the day' '2026-10-20T00:30:00.000+09:00'
    & $at 'without a zone, the 19th at 20:00' '2026-10-19T20:00:00'
    & $at 'without a zone, the 20th at 10:00' '2026-10-20T10:00:00.000'
    & $at 'whole seconds' '2026-10-20T03:00:00Z'
    & $at 'seven fraction digits' '2026-10-20T03:00:00.1234567Z'
    & $at 'a number' '1792465200000'
    $win = @(
        (& $r '2026-10-19T14:59:59.000Z' 'msg_1' 'req_1' @(1, 0, 0, 0)),
        (& $r '2026-10-19T15:00:00.000Z' 'msg_2' 'req_2' @(2, 0, 0, 0)),
        (& $r '2026-10-20T14:59:59.000Z' 'msg_3' 'req_3' @(4, 0, 0, 0)),
        (& $r '2026-10-20T15:00:00.000Z' 'msg_4' 'req_4' @(8, 0, 0, 0)))
    & $h 'local midnight at both ends of today' @(& $f "$A/a.jsonl" $win) @{ days = 1 }
    & $h 'local midnight at both ends of two days' @(& $f "$A/a.jsonl" $win) @{ days = 2 }
    & $h 'a record later today than now, and one tomorrow' @(& $f "$A/a.jsonl" @(
            (& $r '2026-10-20T10:00:00.000Z' 'msg_1' 'req_1' @(1, 0, 0, 0)), (& $r '2026-10-21T10:00:00.000Z' 'msg_2' 'req_2' @(2, 0, 0, 0))))
    $edge = @(
        (& $r '2026-10-12T20:00:00.000Z' 'msg_1' 'req_1' @(1, 0, 0, 0)),
        (& $r '2026-10-13T14:59:59.000Z' 'msg_2' 'req_2' @(2, 0, 0, 0)),
        (& $r '2026-10-13T15:00:00.000Z' 'msg_3' 'req_3' @(4, 0, 0, 0)),
        (& $r '2026-10-13T00:00:00.000Z' 'msg_4' 'req_4' @(8, 0, 0, 0)))
    & $h 'the window start in the UTC day before its first day' @(& $f "$A/a.jsonl" $edge)
    & $h 'days 1' @(& $f "$A/a.jsonl" $win[1..2]) @{ days = 1 }
    & $h 'days 0 is one day' @(& $f "$A/a.jsonl" $win[1..2]) @{ days = 0 }
    & $h 'days -3 is one day' @(& $f "$A/a.jsonl" $win[1..2]) @{ days = -3 }
    & $h 'days 3650 reaches back past every record' $fx1 @{ days = 3650 }
    & $h 'days past what a date holds' $fx1 @{ days = 2147483647 }
    & $h 'days that start on the first day of the calendar' $fx1 @{ days = 738000 }

    # --- the file's own time --------------------------------------------------------------------------------------
    $in1 = @((& $r '2026-10-19T15:30:00.000Z' 'msg_1' 'req_1' @(10, 1, 0, 0)))
    & $h 'a file written just before the window starts is not opened' @(& $f "$A/a.jsonl" $in1 '2026-10-19T14:59:59Z') @{ days = 1 }
    & $h 'a file written a tick before the window starts is not opened' @(& $f "$A/a.jsonl" $in1 '2026-10-19T14:59:59.9999999Z') @{ days = 1 }
    & $h 'a file written when the window starts is opened' @(& $f "$A/a.jsonl" $in1 '2026-10-19T15:00:00Z') @{ days = 1 }
    & $h 'a file written long after its records is opened' @(& $f "$A/a.jsonl" $in1 '2026-12-31T00:00:00Z') @{ days = 1 }
    & $h 'a file a folder down, written before the window' @((& $f "$A/a/b.jsonl" $in1 '2026-10-19T14:59:59Z')) @{ days = 1 }

    # --- a line that is not what a parser takes -------------------------------------------------------------------
    $cut = (& $r $now 'msg_9' 'req_9' @(5, 6, 7, 8))
    $cut = $cut.Substring(0, $cut.IndexOf('"cache_creation_input_tokens"') - 1)
    & $h 'a last line cut off, with no newline' @(& $ft "$A/a.jsonl" ((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)) + "`n" + $cut))
    & $h 'a last line cut off, whose first copy is earlier' @(& $ft "$A/a.jsonl" ((& $r $now 'msg_9' 'req_9' @(500, 600, 0, 0)) + "`n" + $cut))
    & $h 'a last line cut off before its figures' @(& $ft "$A/a.jsonl" ((New-NvUhRec -At $now -Msg 'msg_9' -Req 'req_9' -Tok @(5, 6, 7, 8)).Substring(0, 170)))
    & $h 'a cut line that does not say it is an assistant' @(& $ft "$A/a.jsonl" ('{"role":"assistant","usage":{"input_tokens":5,"output_tokens":6},"timestamp":"' + $now + '"'))
    & $h 'a cut line with no time' @(& $ft "$A/a.jsonl" '{"type":"assistant","message":{"id":"msg_1","usage":{"input_tokens":5,"output_tokens":6')
    & $h 'a cut line that is a turn of zeros' @(& $ft "$A/a.jsonl" ('{"type":"assistant","timestamp":"' + $now + '","message":{"usage" broken'))
    & $h 'a cut line with an id that does not start msg_' @(& $ft "$A/a.jsonl" ('{"type":"assistant","requestId":"req_1","timestamp":"' + $now + '","message":{"id":"abc_1","usage":{"input_tokens":5,"output_tokens":6'))
    & $h 'a cut line whose model is synthetic' @(& $ft "$A/a.jsonl" ('{"type":"assistant","timestamp":"' + $now + '","message":{"id":"msg_1","model":"<synthetic>","usage":{"input_tokens":5,"output_tokens":6'))
    & $h 'a cut line before the first date of the window' @(& $ft "$A/a.jsonl" '{"type":"assistant","timestamp":"2026-10-01T03:00:00.000Z","message":{"id":"msg_1","usage":{"input_tokens":5,"output_tokens":6')
    # a cut line's stamp is plain text to [datetime]::TryParse, which .NET (pwsh 7) holds to an offset of 14:00; a whole line's is made a date by the JSON reader first
    & $h 'a cut line with an offset of +15:00' @(& $ft "$A/a.jsonl" '{"type":"assistant","timestamp":"2026-10-20T01:00:00+15:00","message":{"id":"msg_1","usage":{"input_tokens":5,"output_tokens":6')
    & $h 'a cut line with an offset of +14:00' @(& $ft "$A/a.jsonl" '{"type":"assistant","timestamp":"2026-10-20T01:00:00+14:00","message":{"id":"msg_1","usage":{"input_tokens":5,"output_tokens":6')
    & $h 'a whole line with an offset of +15:00' @(& $ft "$A/a.jsonl" '{"type":"assistant","timestamp":"2026-10-20T01:00:00+15:00","message":{"id":"msg_1","usage":{"input_tokens":5,"output_tokens":6}}}')
    & $h 'a line that is no JSON and no assistant' @(& $ft "$A/a.jsonl" ('{"usage":"u","who":"assistant" broken' + "`n" + (& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0))))
    & $h 'a line that is JSON but cut by a comma' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['zz'] = [ordered]@{ q = 1 } }).Replace('"zz":{"q":1}', '"zz":{"q":1,}')))
    $zzn = { param($o) $o['zz'] = [ordered]@{ a = 1; A_TWIN = 2 } }
    & $h 'keys that differ only in case: counted' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) $zzn)))
    & $h 'keys that differ only in case, and a nested figure repeated after the usage' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['zz'] = [ordered]@{ a = 1; A_TWIN = 2 }; $o['more'] = [ordered]@{ input_tokens = 77; output_tokens = 88; model = 'other'; id = 'msg_late' } })))
    & $h 'keys that differ only in case, in a record with no ids' @(& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Tok @(10, 1, 0, 0) -Mod $zzn), (New-NvUhRec -At $now -Tok @(10, 1, 0, 0) -Mod $zzn)))
    & $h 'keys that differ only in case, a copy of an earlier message' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)), (& $r $now 'msg_1' 'req_1' @(99, 9, 0, 0) $zzn)))
    & $h 'keys that differ only in case, a synthetic model' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['zz'] = [ordered]@{ a = 1; A_TWIN = 2 }; $o['message']['model'] = '<synthetic>' })))
    & $h 'keys that differ only in case, a time out of the window' @(& $f "$A/a.jsonl" @((& $r '2026-10-01T03:00:00.000Z' 'msg_1' 'req_1' @(10, 1, 0, 0) $zzn)))
    & $h 'keys that differ only in case, with an id in a nested object first' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['zz'] = [ordered]@{ a = 1; A_TWIN = 2 }; $o['message']['content'] = @([ordered]@{ type = 'tool_use'; id = 'msg_tool'; input = [ordered]@{ q = 1 } }) })))
    & $h 'keys that differ only in case, a figure with a fraction' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['zz'] = [ordered]@{ a = 1; A_TWIN = 2 }; $o['message']['usage']['input_tokens'] = 5.5 })))
    & $h 'a record that parses and a pretty-spaced one' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)), (& $r $now 'msg_2' 'req_2' @(20, 2, 0, 0)).Replace('"usage":', '"usage" : ').Replace('"type":"assistant"', '"type" : "assistant"').Replace('"timestamp":', '"timestamp" : ')))
    & $h 'a key the pre-filter cannot see, written with an escape' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)).Replace('"usage":', '"\u0075sage":')))
    & $h 'a type the pre-filter cannot see, written with an escape' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)).Replace('"type":"assistant"', '"type":"assist\u0061nt"').Replace('"role":"assistant"', '"role":"x"')))
    & $h 'a padded line between two records' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)), '@pad:70000', (& $r $now 'msg_2' 'req_2' @(20, 2, 0, 0))))
    & $h 'a very long record' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['message']['content'] = @([ordered]@{ type = 'text'; text = ('y' * 300000) }) })))

    # --- how a file is read ---------------------------------------------------------------------------------------
    $l1 = & $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)
    $l2 = & $r $now 'msg_2' 'req_2' @(20, 2, 0, 0)
    & $h 'a file led by a byte order mark' @(New-NvUhFile -Path "$A/a.jsonl" -Lines @($l1, $l2) -Bom)
    & $h 'CRLF line ends' @(& $ft "$A/a.jsonl" ($l1 + "`r`n" + $l2 + "`r`n"))
    & $h 'a lone CR between records' @(& $ft "$A/a.jsonl" ($l1 + "`r" + $l2))
    & $h 'no newline after the last record' @(& $ft "$A/a.jsonl" ($l1 + "`n" + $l2))
    & $h 'blank lines between records' @(& $ft "$A/a.jsonl" ("`n`n" + $l1 + "`n`n`n" + $l2 + "`n`n"))
    & $h 'an empty file' @(& $ft "$A/a.jsonl" '')
    & $h 'a byte order mark on the second line' @(& $ft "$A/a.jsonl" ($l1 + "`n" + [string][char]0xFEFF + $l2 + "`n"))
    & $h 'a byte order mark on the second line of a record cut off' @(& $ft "$A/a.jsonl" ($l1 + "`n" + [string][char]0xFEFF + $cut))
    & $h 'a record with text past ASCII' @(& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0) { param($o) $o['message']['content'] = @([ordered]@{ type = 'text'; text = ('caf' + [char]0xE9 + ' ' + [char]0xD55C + [char]0xAE00) }) })))
    & $h 'a file that is not a transcript by its name' @(
        (& $f "$A/a.json" @($l1)), (& $f "$A/a.jsonl.bak" @($l1)), (& $f "$A/jsonl" @($l1)), (& $f "$A/a.txt" @($l1)), (& $f "$A/b.jsonl" @($l2)))
    & $h 'a name in capitals' @(& $f "$A/A.JSONL" @($l1))
    & $h 'a folder named like a transcript' @(& $f "$A/x.jsonl/y.jsonl" @($l1))
    & $h 'a transcript deep in folders' @(& $f "$A/a/b/c/d/e.jsonl" @($l1))

    # --- the folders of a root ------------------------------------------------------------------------------------
    & $h 'an empty root' @() @{ dirs = @('@/claude/projects') }
    & $h 'a project folder with no files' @() @{ dirs = @("$A") }
    & $h 'a file in the root is no project' @(& $f '@/claude/projects/x.jsonl' @($l1))
    & $h 'every project, none matching the cwd' @(
        (& $f "$A/a.jsonl" @($l1)), (& $f "$M/a.jsonl" @($l2))) @{ cwd = 'C:\work\other' }
    & $h 'the cwd in other letters finds its project' @(
        (& $f "$A/a.jsonl" @($l1)), (& $f "$M/a.jsonl" @($l2))) @{ cwd = 'c:\WORK\ProjA' }
    & $h 'a cwd with a slash after it' @(
        (& $f "$A/a.jsonl" @($l1)), (& $f "$M/a.jsonl" @($l2))) @{ cwd = 'C:\work\projA\' }
    & $h 'a cwd with forward slashes' @(
        (& $f "$A/a.jsonl" @($l1)), (& $f "$M/a.jsonl" @($l2))) @{ cwd = 'C:/work/projA/' }
    & $h 'a cwd that is a prefix of a project' @(
        (& $f "$A/a.jsonl" @($l1)), (& $f "$M/a.jsonl" @($l2))) @{ cwd = 'C:\work\proj' }
    & $h 'a cwd with a letter past ASCII' @(
        (& $f ('@/claude/projects/C--work-caf-/a.jsonl') @($l1)), (& $f "$A/a.jsonl" @($l2))) @{ cwd = ('C:\work\caf' + [char]0xE9) }
    & $h 'a cwd that is a drive root' @(
        (& $f '@/claude/projects/C--/a.jsonl' @($l1)), (& $f '@/claude/projects/C-/a.jsonl' @($l2)), (& $f "$A/a.jsonl" @((& $r $now 'msg_3' 'req_3' @(30, 3, 0, 0))))) @{ cwd = 'C:\' }
    & $h 'every project with allProjects, though the cwd has one' @(
        (& $f "$A/a.jsonl" @($l1)), (& $f "$M/a.jsonl" @($l2))) @{ allProjects = $true }

    # --- by project -----------------------------------------------------------------------------------------------
    $bp = @{ byProject = $true; allProjects = $true }
    & $h 'by project: the leaf of the first cwd, in a user line too' @(
        (& $f "$A/a.jsonl" @('{"type":"user","cwd":"C:\\other\\place","note":"x"}', (& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0))))) $bp
    & $h 'by project: two slugs of one leaf are one row' @(
        (& $f '@/claude/projects/C--a-app/a.jsonl' @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0) -Cwd 'C:\a\app'))),
        (& $f '@/claude/projects/C--b-app/a.jsonl' @((New-NvUhRec -At $now -Msg 'msg_2' -Req 'req_2' -Tok @(20, 2, 0, 0) -Cwd 'C:\b\app'))),
        (& $f '@/claude/projects/C--c-other/a.jsonl' @((New-NvUhRec -At $now -Msg 'msg_3' -Req 'req_3' -Tok @(5, 0, 0, 0) -Cwd 'C:\c\other')))) $bp
    & $h 'by project: a project with no cwd keeps its slug' @(
        (& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0) -NoCwd))),
        (& $f "$M/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_2' -Req 'req_2' -Tok @(20, 2, 0, 0) -Cwd 'C:\work\projA-Mobile')))) $bp
    & $h 'by project: a cwd with escaped backslashes and a slash after' @(
        (& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0) -Cwd 'D:\my work\the app\')))) $bp
    & $h 'by project: a cwd with forward slashes' @(
        (& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0) -Cwd '/home/me/app/')))) $bp
    & $h 'by project: a cwd with an escaped quote' @(
        (& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0) -Cwd 'C:\work\say "hi"')))) $bp
    & $h 'by project: a cwd of a drive and a name, with no slash' @(
        (& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0) -Cwd 'C:foo')))) $bp
    & $h 'by project: a cwd of a drive and a relative path' @(
        (& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0) -Cwd 'C:foo\bar\')))) $bp
    & $h 'by project: a cwd on a share' @(
        (& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0) -Cwd '\\host\share\x')))) $bp
    & $h 'by project: the leaf is read from the first file that holds one' @(
        (& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0) -Cwd 'C:\first\one'))),
        (& $f "$A/b.jsonl" @((New-NvUhRec -At $now -Msg 'msg_2' -Req 'req_2' -Tok @(20, 2, 0, 0) -Cwd 'C:\second\two')))) $bp
    & $h 'by project: a file before the window does not give the leaf' @(
        (& $f "$A/a.jsonl" @((New-NvUhRec -At '2026-09-01T03:00:00.000Z' -Msg 'msg_0' -Req 'req_0' -Tok @(1, 0, 0, 0) -Cwd 'C:\old\name')) '2026-09-01T03:00:00Z'),
        (& $f "$A/b.jsonl" @((New-NvUhRec -At $now -Msg 'msg_2' -Req 'req_2' -Tok @(20, 2, 0, 0) -Cwd 'C:\new\name2')))) $bp
    & $h 'by project: a project that has only old files has no row' @(
        (& $f "$A/a.jsonl" @((New-NvUhRec -At '2026-09-01T03:00:00.000Z' -Msg 'msg_0' -Req 'req_0' -Tok @(1, 0, 0, 0))) '2026-09-01T03:00:00Z'),
        (& $f "$M/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_2' -Req 'req_2' -Tok @(20, 2, 0, 0) -Cwd 'C:\work\projA-Mobile'))) ) $bp
    & $h 'by project: the cwd with a space after the colon is not found' @(
        (& $f "$A/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 1, 0, 0) -Cwd 'C:\work\spaced').Replace('"cwd":', '"cwd" : ')))) $bp
    & $h 'by project: three projects, the largest total first' @(
        (& $f '@/claude/projects/C--p-one/a.jsonl' @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(10, 0, 0, 0) -Cwd 'C:\p\one'))),
        (& $f '@/claude/projects/C--p-two/a.jsonl' @((New-NvUhRec -At $now -Msg 'msg_2' -Req 'req_2' -Tok @(1, 2, 3, 300) -Cwd 'C:\p\two'))),
        (& $f '@/claude/projects/C--p-three/a.jsonl' @((New-NvUhRec -At $now -Msg 'msg_3' -Req 'req_3' -Tok @(0, 0, 50, 0) -Cwd 'C:\p\three'))),
        (& $f '@/claude/projects/C--p-four/a.jsonl' @((New-NvUhRec -At $now -Msg 'msg_4' -Req 'req_4' -Tok @(0, 0, 0, 49) -Cwd 'C:\p\four')))) $bp
    & $h 'by project: a total that adds the four kinds' @(
        (& $f '@/claude/projects/C--p-one/a.jsonl' @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(100, 0, 0, 0) -Cwd 'C:\p\one'))),
        (& $f '@/claude/projects/C--p-two/a.jsonl' @((New-NvUhRec -At $now -Msg 'msg_2' -Req 'req_2' -Tok @(1, 1, 1, 99) -Cwd 'C:\p\two')))) $bp
    & $h 'by project: this project alone' @(
        (& $f "$A/a.jsonl" @($l1)), (& $f "$M/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_2' -Req 'req_2' -Tok @(20, 2, 0, 0) -Cwd 'C:\work\projA-Mobile')))) @{ byProject = $true }
    & $h 'by project: several days of one project are one row' @(
        (& $f "$A/a.jsonl" @((& $r $now 'msg_1' 'req_1' @(10, 1, 0, 0)), (& $r '2026-10-17T03:00:00.000Z' 'msg_2' 'req_2' @(20, 2, 0, 0))))) $bp
    & $h 'by project: a duplicate in the other project' @(
        (& $f "$A/a.jsonl" @($l1)), (& $f "$M/a.jsonl" @((New-NvUhRec -At $now -Msg 'msg_1' -Req 'req_1' -Tok @(99, 9, 0, 0) -Cwd 'C:\work\projA-Mobile')))) $bp

    # --- Format-ChatUsageCount ------------------------------------------------------------------------------------
    foreach ($n in 0, 1, 950, 999, 1000, 1001, 1049, 1050, 1051, 9999, 12300, 12349, 12350, 12351, 99949, 99950, 99999, 100000, 123456, 999499, 999500, 999999, 1000000, 1049999, 1050000, 1250000, 1750000, 4100000, 99949999, 99950000, 99999999, 100000000, 123456789, 12345678901, 9223372036854775807, -1, -1500, -1250000) {
        [ordered]@{ name = "count: $n"; input = [ordered]@{ do = 'count'; n = $n } }
    }
    [ordered]@{ name = 'count: every hundred and fifty from 1050 to 19950'; input = [ordered]@{ do = 'count'; from = 1050; to = 19950; step = 100 } }
    [ordered]@{ name = 'count: every hundred thousand and fifty thousand from 1050000 to 19950000'; input = [ordered]@{ do = 'count'; from = 1050000; to = 19950000; step = 100000 } }
    [ordered]@{ name = 'count: every thousand and one from 1 to 99999'; input = [ordered]@{ do = 'count'; from = 1; to = 99999; step = 1001 } }
    [ordered]@{ name = 'count: every quarter million'; input = [ordered]@{ do = 'count'; from = 250000; to = 99750000; step = 250000 } }
} -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    Use-NvCulture 'en-US' {
        Use-NvTimeZone 'Korea Standard Time' {
            Use-NvClock '2026-10-20T03:00:00Z' {
                switch ([string]$In.do) {
                    'count' {
                        if ($In.PSObject.Properties['from']) {
                            $out = New-Object System.Collections.Generic.List[string]
                            for ($k = [int64]$In.from; $k -le [int64]$In.to; $k += [int64]$In.step) { [void]$out.Add((Format-ChatUsageCount $k)) }
                            return , @($out.ToArray())
                        }
                        return (Format-ChatUsageCount ([int64]$In.n))
                    }
                    'history' {
                        foreach ($d in @($In.dirs)) { if ($d) { $null = New-Item -ItemType Directory -Force -Path (Expand-NvOverlayUsagePath ([string]$d) $data) } }
                        Write-NvOverlayUsageFiles $In.files $data
                        $p = @{ Days = [int]$In.days; Cwd = [string]$In.cwd; Root = (Expand-NvOverlayUsagePath ([string]$In.root) $data); Now = (Get-Date) }
                        if ($In.byProject) { $p['ByProject'] = $true }
                        if ($In.allProjects) { $p['AllProjects'] = $true }
                        try { $rows = @(Get-ChatUsageHistory @p) } catch { return [ordered]@{ error = $true } }
                        return , @(foreach ($row in $rows) {
                                [ordered]@{ Key = [string]$row.Key; Input = [int64]$row.Input; Output = [int64]$row.Output; CacheWrite = [int64]$row.CacheWrite; CacheRead = [int64]$row.CacheRead; Turns = [int]$row.Turns }
                            })
                    }
                }
                throw "no such do: $($In.do)"
            }
        }
    }
}
