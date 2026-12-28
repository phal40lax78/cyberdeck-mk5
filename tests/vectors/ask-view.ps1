# tests/vectors/ask-view.ps1: native/vectors/ask-view.json.
# What a needs input alert's page carries about the question its chat waits
# on: the real Get-ChatqAskView (src/ask.ps1) over a data folder of the
# case's own. input: `session` the chat, `lines` its transcript (null: no
# file), `config` config.json, `requests` the files of data/ask/, `alive` the
# rids whose hook is still there. The clock is pinned and the zone UTC.
# A %<letter><n>% in a line or a request's questionsRaw is that letter n
# times. Read by native/crates/chatq-core/tests/ask_view_vectors.rs.

$script:NvAvSid = '11111111-2222-3333-4444-555555555555'
$script:NvAvNow = '2026-10-15T05:00:00.000Z'

function Expand-NvAv([string]$Text) {
    return [regex]::Replace($Text, '%([a-z])(\d+)%', { param($m) $m.Groups[1].Value * [int]$m.Groups[2].Value })
}

function Get-NvAvCall([string]$Questions, [string]$Id = 'toolu_0123456789abcdef', [string]$At = '2026-10-15T04:00:00.000Z') {
    '{"type":"assistant"' + $(if ($At) { ',"timestamp":"' + $At + '"' }) + ',"message":{"role":"assistant","content":[{"type":"tool_use","id":"' + $Id + '","name":"AskUserQuestion","input":{"questions":' + $Questions + '}}]}}'
}

function New-NvAvCase([string]$Name, $Fields) {
    $q = '[{"question":"Which one?","header":"Pick","multiSelect":false,"options":[{"label":"A","description":"first"},{"label":"B","description":"second"}]}]'
    $on = '{"ntfy":{"topic":{"value":"t","protected":false}},"reply":{"on":true,"topic":{"value":"r","protected":false},"key":{"value":"' + ('A' * 43) + '","protected":false}}}'
    $i = [ordered]@{ session = $script:NvAvSid; lines = @((Get-NvAvCall $q)); config = $on; requests = @(); alive = @() }
    foreach ($f in $Fields.GetEnumerator()) { $i[$f.Key] = $f.Value }
    [ordered]@{ name = $Name; input = $i }
}

# a request of the case's session, open for an hour unless said otherwise
function New-NvAvReq($Fields) {
    $r = [ordered]@{
        rid = 'r1'; session = $script:NvAvSid; state = 'open'; toolUseId = 'toolu_0123456789abcdef'
        at = '2026-10-15T04:00:01.000Z'; until = '2026-10-15T06:00:00.000Z'; lock = $true
        questionsRaw = '[{"question":"Which one?","header":"Pick","multiSelect":false,"options":[{"label":"A","description":"first"},{"label":"B","description":"second"}]}]'
    }
    if ($Fields) { foreach ($f in $Fields.GetEnumerator()) { $r[$f.Key] = $f.Value } }
    $r
}

Register-NvVector -Name 'ask-view' -About 'Get-ChatqAskView (src/ask.ps1) over input.lines as the chat''s transcript, input.config as config.json and input.requests as data/ask/, the hooks of input.alive still there, the clock 2026-10-15T05:00Z and the zone UTC. -> {view}: null when nothing is pending, else {k, at, more, cut, q} and can with rid, qh, until, or why. Rust: chatq_core::askview' -Cases {
    $on = (New-NvAvCase 'x' @{}).input.config
    $withAsk = { param([string]$ask) $on.Substring(0, $on.Length - 1) + ',"ask":' + $ask + '}' }
    $call = { param($q) @{ lines = @((Get-NvAvCall $q)) } }
    $req = { param($f, $alive = @('r1')) @{ requests = @((New-NvAvReq $f)); alive = @($alive) } }

    New-NvAvCase 'no file' @{ lines = $null }
    New-NvAvCase 'no question' @{ lines = @('{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"hi"}]}}') }
    New-NvAvCase 'a call with no questions' (& $call '[]')
    New-NvAvCase 'off: ask switched off' @{ config = (& $withAsk '{"on":false}') }
    New-NvAvCase 'off: replies not paired' @{ config = '{"ntfy":{"topic":{"value":"t","protected":false}}}' }
    New-NvAvCase 'off: no config' @{ config = '{}' }
    New-NvAvCase 'hook: no request' @{}
    New-NvAvCase 'open and alive' (& $req $null)
    New-NvAvCase 'open, its hook gone' (& $req $null @())
    New-NvAvCase 'open, its time past' (& $req @{ until = '2026-10-15T04:30:00.000Z' })
    New-NvAvCase 'answered already' (& $req @{ state = 'answered' })
    New-NvAvCase 'no until' (& $req @{ state = 'answered'; until = $null })
    New-NvAvCase 'declined: mode' @{ requests = @((New-NvAvReq ([ordered]@{ state = 'declined'; why = 'mode'; mode = 'bypassPermissions' }))); config = $on.Replace('"reply":{', '"reply":{"maxMode":" acceptedits ",') }
    New-NvAvCase 'declined: cli' (& $req ([ordered]@{ state = 'declined'; why = 'cli'; cli = '2.1.1' }))
    New-NvAvCase 'declined: busy' (& $req ([ordered]@{ state = 'declined'; why = 'busy' }))
    New-NvAvCase 'another chat''s request' (& $req @{ session = '99999999-2222-3333-4444-555555555555' })
    New-NvAvCase 'the session in another case' (& $req @{ session = $script:NvAvSid.ToUpperInvariant() })
    New-NvAvCase 'another call''s request' (& $req @{ toolUseId = 'toolu_other' })
    New-NvAvCase 'no call id, made after the call' (& $req @{ toolUseId = $null })
    New-NvAvCase 'no call id, made before the call' (& $req @{ toolUseId = $null; at = '2026-10-15T03:00:00.000Z' })
    New-NvAvCase 'other questions' (& $req @{ questionsRaw = '[{"question":"Which one?","header":"Pick","multiSelect":false,"options":[{"label":"a","description":"first"},{"label":"B","description":"second"}]}]' })
    New-NvAvCase 'the newest of two requests' @{ requests = @((New-NvAvReq @{ rid = 'r1' }), (New-NvAvReq @{ rid = 'r2'; at = '2026-10-15T04:00:02.000Z' })); alive = @('r1', 'r2') }
    New-NvAvCase 'more questions and options than are shown' (& $call ('[' + ((1..5 | ForEach-Object { '{"question":"Q' + $_ + '","options":[{"label":"1"},{"label":"2"},{"label":"3"},{"label":"4"},{"label":"5"}]}' }) -join ',') + ']'))
    New-NvAvCase 'each part cut' (& $call '[{"question":"%q2001%","header":"%h61%","options":[{"label":"%l301%","description":"short"},{"label":"ok","description":"%d2001%"}]}]')
    New-NvAvCase 'a cut through a surrogate pair' (& $call ('[{"question":"Q","header":"%h59%' + [char]::ConvertFromUtf32(0x1F600) + 'tail","options":[]}]'))
    New-NvAvCase 'a cut after spaces' (& $call '[{"question":"Q","header":"%h50%          tail","options":[]}]')
    New-NvAvCase 'past the total, the longest first' (& $call ('[' + ((1..3 | ForEach-Object { '{"question":"Q' + $_ + '","options":[{"label":"a","description":"%a1500%"},{"label":"b","description":"%b2000%"},{"label":"c","description":"%c1999%"}]}' }) -join ',') + ']'))
} -Expect {
    param($In, $Name)
    $dir = Enter-NvData $Name
    $u8 = $script:NvUtf8
    [IO.File]::WriteAllBytes((Join-Path $dir 'config.json'), $u8.GetBytes([string]$In.config))
    $t = Join-Path $dir "$($In.session).jsonl"
    if ($null -ne $In.lines) { [IO.File]::WriteAllBytes($t, $u8.GetBytes((Expand-NvAv ((@($In.lines) -join "`n") + "`n")))) }
    New-Item -ItemType Directory -Force -Path $script:ChatqAskDir | Out-Null
    foreach ($r in @($In.requests)) {
        [IO.File]::WriteAllBytes((Join-Path $script:ChatqAskDir "$($r.rid).req.json"), $u8.GetBytes((Expand-NvAv (ConvertTo-Json $r -Depth 5))))
    }
    $alive = @($In.alive)
    $was = $script:ChatqAskAliveSeam
    try {
        $script:ChatqAskAliveSeam = { param($Req) $alive -contains $Req.rid }.GetNewClosure()
        $script:ChatqAskCache = @{}
        $got = Use-NvTimeZone 'UTC' { Use-NvClock $script:NvAvNow { Get-ChatqAskView ([string]$In.session) $t } }
    }
    finally {
        $script:ChatqAskAliveSeam = $was
        Exit-NvData
    }
    return [ordered]@{ view = $got }
}
