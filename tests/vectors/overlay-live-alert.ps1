# tests/vectors/overlay-live-alert.ps1: one live alert about a chat you run
# yourself, as the Rust host does it itself
# (native/overlay/collect/src/phonesteps.rs, live_alert). The generator for
# native/vectors/overlay-live-alert.json; the runner is
# native/overlay/collect/tests/live_alert.rs.
#
# Every case is the whole step, Invoke-ChatOverlayActStep live-alert, over a
# data/ of its own: `config` config.json's text, the job's args as the host
# sends them, `files` by their path under data/ (a transcript, a job, the
# held titles). <d> in an input or an answer is that data folder. The clock is
# pinned and the zone UTC.
#
# An answer is the step's done and outcome, the outbox's files, how many
# senders were started and the overlay log lines; {threw} where the step does.

$script:NvLaNow = '2026-10-15T05:00:00.000Z'

# a transcript's lines, one record each
function Get-NvLaLines([object[]]$Records) {
    (@(foreach ($r in $Records) { ConvertTo-NvJson $r -Compress }) -join "`n") + "`n"
}

function Get-NvLaSaid([string]$Text) {
    [ordered]@{ type = 'assistant'; uuid = 'u2'; timestamp = '2026-10-15T04:00:00.000Z'; cwd = 'C:\work\app'; message = [ordered]@{ role = 'assistant'; content = @([ordered]@{ type = 'text'; text = $Text }); stop_reason = 'end_turn' } }
}

function Get-NvLaAsked([string]$Text) {
    [ordered]@{ type = 'user'; uuid = 'u1'; timestamp = '2026-10-15T03:59:00.000Z'; cwd = 'C:\work\app'; message = [ordered]@{ role = 'user'; content = $Text } }
}

function Get-NvLaTool([string]$Name) {
    [ordered]@{ type = 'assistant'; uuid = 'u3'; timestamp = '2026-10-15T04:00:00.000Z'; message = [ordered]@{ role = 'assistant'; content = @([ordered]@{ type = 'tool_use'; id = 'toolu_1'; name = $Name; input = [ordered]@{} }); stop_reason = 'tool_use' } }
}

function Get-NvLaLimit($Resets = 1792047600) {
    $r = [ordered]@{ type = 'assistant'; uuid = 'u4'; timestamp = '2026-10-15T04:00:00.000Z'; error = 'rate_limit'; isApiErrorMessage = $true; message = [ordered]@{ role = 'assistant'; content = @([ordered]@{ type = 'text'; text = "You've hit your session limit" }) } }
    if ($null -ne $Resets) { $r['quotaLimits'] = [ordered]@{ resetsAt = $Resets } }
    $r
}

function Get-NvLaOver {
    [ordered]@{ type = 'assistant'; uuid = 'u5'; timestamp = '2026-10-15T04:00:00.000Z'; error = 'server_error'; isApiErrorMessage = $true; apiErrorStatus = 529; message = [ordered]@{ role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'API Error: 529 Overloaded' }) } }
}

function Get-NvLaFile([string]$Path, [string]$Text) { [ordered]@{ path = $Path; text = $Text } }

# the transcript the job's text names
function Get-NvLaChat([object[]]$Records) { Get-NvLaFile 't.jsonl' (Get-NvLaLines $Records) }

function Get-NvLaText($Path = '<d>\t.jsonl', $Custom = 'Fix the build', $Sidecar = $null, $Ai = $null, $First = $null) {
    [ordered]@{ path = $Path; customTitle = $Custom; sidecar = $Sidecar; aiTitle = $Ai; first = $First }
}

function New-NvLaCase([string]$Name, $Fields) {
    $i = [ordered]@{ config = '{"ntfy":{"topic":"t"}}'; sid = 's1'; event = 'done'; jobId = $null
        entries = @([ordered]@{ Cwd = 'C:\work\app'; Name = 'app 1'; WaitingFor = $null })
        text = (Get-NvLaText); auto = $null; claudeHome = '<default>'
        files = @(Get-NvLaChat @((Get-NvLaAsked 'go'), (Get-NvLaSaid 'Done. All green.'))) }
    foreach ($f in $Fields.GetEnumerator()) { $i[$f.Key] = $f.Value }
    [ordered]@{ name = $Name; input = $i }
}

Register-NvVector -Name 'overlay-live-alert' -About 'Invoke-ChatOverlayActStep live-alert (src/overlay-host.ps1): Test-ChatqLiveStoppedByHand and Send-ChatqLiveAlertFor (src/phone.ps1) over a data folder of the case''s own, the clock 2026-10-15T05:00Z and the zone UTC. outbox: the files written; starts: senders started; log: overlay log lines; threw: the step threw' -Cases {
    $wait = @([ordered]@{ Cwd = 'C:\work\app\'; Name = 'app 1'; WaitingFor = ' permission prompt ' })
    $blank = @([ordered]@{ Cwd = ''; Name = ''; WaitingFor = $null })
    $bare = Get-NvLaText -Custom $null
    New-NvLaCase 'done' @{}
    New-NvLaCase 'done, it asks' @{ files = @(Get-NvLaChat @((Get-NvLaSaid "Built.`n`nShip it now?"))) }
    New-NvLaCase 'done, a reply of fences alone' @{ files = @(Get-NvLaChat @((Get-NvLaSaid '```x```'))) }
    New-NvLaCase 'done, Hangul and emoji across the cut' @{ files = @(Get-NvLaChat @((Get-NvLaSaid (([string][char]0xD55C) * 150 + ([string][char]::ConvertFromUtf32(0x1F600)) * 40)))) }
    New-NvLaCase 'done, your own turn last' @{ files = @(Get-NvLaChat @((Get-NvLaAsked 'go'))) }
    New-NvLaCase 'done, no transcript' @{ text = (Get-NvLaText -Path $null); files = @() }
    New-NvLaCase 'done, the transcript gone' @{ files = @() }
    New-NvLaCase 'stopped' @{ files = @(Get-NvLaChat @((Get-NvLaSaid 'x'), (Get-NvLaAsked '[Request interrupted by user]'))) }
    New-NvLaCase 'a side chat' @{ files = @(Get-NvLaFile 't.jsonl' ('{"isSidechain":true,"type":"user"}' + "`n")) }
    New-NvLaCase 'sidechain on a later line' @{ files = @(Get-NvLaFile 't.jsonl' ('{"type":"user"}' + "`n" + '{"isSidechain":true}' + "`n")) }
    New-NvLaCase 'needs input' @{ event = 'needs input'; entries = $wait }
    New-NvLaCase 'needs input, a tool' @{ event = 'needs input'; entries = $wait; files = @(Get-NvLaChat @((Get-NvLaTool 'Bash'))) }
    New-NvLaCase 'needs input, a question' @{ event = 'needs input'; files = @(Get-NvLaChat @((Get-NvLaTool 'Bash'), (Get-NvLaTool 'AskUserQuestion'))) }
    New-NvLaCase 'needs input, a plan' @{ event = 'needs input'; entries = $wait; files = @(Get-NvLaChat @((Get-NvLaTool 'ExitPlanMode'))) }
    New-NvLaCase 'needs input, nothing said, no cwd' @{ event = 'needs input'; entries = $blank; files = @(); text = (Get-NvLaText -Path $null) }
    New-NvLaCase 'limited with a job' @{ event = 'limited'; jobId = 'j1'; files = @(Get-NvLaChat @((Get-NvLaLimit))) }
    New-NvLaCase 'limited, auto armed' @{ event = 'limited'; jobId = 'j1'; auto = [ordered]@{ state = 'armed'; at = '07:00'; tag = 'auto' }; files = @(Get-NvLaChat @((Get-NvLaLimit))) }
    New-NvLaCase 'limited, auto due' @{ event = 'limited'; auto = [ordered]@{ state = 'due'; at = 'now'; tag = $null }; files = @(Get-NvLaChat @((Get-NvLaLimit))) }
    New-NvLaCase 'limited, auto off with a tag' @{ event = 'limited'; auto = [ordered]@{ state = 'off'; at = $null; tag = 'no auto: the mode' }; files = @(Get-NvLaChat @((Get-NvLaLimit))) }
    New-NvLaCase 'limited, no reset' @{ event = 'limited'; files = @(Get-NvLaChat @((Get-NvLaLimit $null))) }
    New-NvLaCase 'done that the limit ended' @{ files = @(Get-NvLaChat @((Get-NvLaLimit))) }
    New-NvLaCase 'done that the limit ended, limited not let through' @{ config = '{"ntfy":{"topic":"t"},"phoneEvents":["done"]}'; files = @(Get-NvLaChat @((Get-NvLaLimit))) }
    New-NvLaCase 'overloaded' @{ files = @(Get-NvLaChat @((Get-NvLaOver))) }
    New-NvLaCase 'overloaded, auto armed' @{ auto = [ordered]@{ state = 'armed'; at = '05:10'; tag = $null }; files = @(Get-NvLaChat @((Get-NvLaOver))) }
    New-NvLaCase 'title from the sidecar' @{ text = (Get-NvLaText -Custom $null -Sidecar 'From the sidecar' -Ai 'Ai') }
    New-NvLaCase 'title from the AI' @{ text = (Get-NvLaText -Custom $null -Ai 'Ai title') }
    New-NvLaCase 'title from the tail records' @{ text = $bare; files = @(Get-NvLaChat @((Get-NvLaSaid 'ok'), [ordered]@{ type = 'ai-title'; aiTitle = 'From the tail'; sessionId = 's1' })) }
    New-NvLaCase 'the custom title of the tail over the AI''s' @{ text = $bare; files = @(Get-NvLaChat @([ordered]@{ type = 'custom-title'; customTitle = 'Mine'; sessionId = 's1' }, [ordered]@{ type = 'ai-title'; aiTitle = 'Theirs'; sessionId = 's1' }, (Get-NvLaSaid 'ok'))) }
    New-NvLaCase 'a held title over the first prompt' @{ text = (Get-NvLaText -Custom $null -First 'my secret prompt'); files = @((Get-NvLaChat @((Get-NvLaSaid 'ok'))), (Get-NvLaFile 'held-titles.json' '{"s1":{"title":"chat from the phone"}}')) }
    New-NvLaCase 'a job''s held title' @{ text = (Get-NvLaText -Custom $null -First 'my secret prompt'); files = @((Get-NvLaChat @((Get-NvLaSaid 'ok'))), (Get-NvLaFile 'queue/j9.json' '{"id":"j9","seq":1,"state":"done","sessionId":"s1","titleHeld":true,"title":"held by the job","provider":"claude"}')) }
    New-NvLaCase 'title from the first prompt' @{ text = (Get-NvLaText -Custom $null -First "first`nprompt   here") }
    New-NvLaCase 'title from the registry name' @{ text = $bare }
    New-NvLaCase 'no title at all' @{ text = $bare; entries = $blank }
    New-NvLaCase 'a long title' @{ text = (Get-NvLaText -Custom ('long ' * 30)) }
    New-NvLaCase 'found under the claude home' @{ text = $null; claudeHome = '<d>\ch'; files = @(Get-NvLaFile 'ch/projects/C--work-app/s1.jsonl' (Get-NvLaLines @((Get-NvLaSaid 'Found.')))) }
    New-NvLaCase 'found in another project' @{ text = $null; claudeHome = '<d>\ch'; files = @(Get-NvLaFile 'ch/projects/elsewhere/s1.jsonl' (Get-NvLaLines @((Get-NvLaSaid 'Found.')))) }
    New-NvLaCase 'the default home spelled out' @{ claudeHome = '<default>\' }
    New-NvLaCase 'a turn that throws' @{ files = @(Get-NvLaChat @((Get-NvLaLimit 'abc'))) }
} -Expect {
    param($In, $Name)
    $dir = Enter-NvData $Name
    $u8 = $script:NvUtf8
    $at = { param([string]$s) $s.Replace('<d>', $dir) }
    [IO.File]::WriteAllBytes((Join-Path $dir 'config.json'), $u8.GetBytes([string]$In.config))
    foreach ($f in @($In.files)) {
        $p = Join-Path $dir ([string]$f.path).Replace('/', '\')
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
        [IO.File]::WriteAllBytes($p, $u8.GetBytes([string]$f.text))
    }
    $script:NvLaLog = [System.Collections.Generic.List[object]]::new()
    $script:NvLaStarts = 0
    function Write-ChatOverlayLog { param([string]$Text, [switch]$Always) [void]$script:NvLaLog.Add([ordered]@{ text = $Text; always = [bool]$Always }) }
    function Start-ChatqOutboxSender { $script:NvLaStarts++; return $true }
    $who = [string]$In.claudeHome
    if ($who.StartsWith('<default>')) { $who = (Join-Path $HOME '.claude') + $who.Substring(9) }
    else { $who = & $at $who }
    $a = [ordered]@{ sessionId = $In.sid; event = $In.event; jobId = $In.jobId; entries = @($In.entries); text = $In.text; auto = $In.auto; claudeHome = $who }
    if ($a.text -and $a.text.path) {
        $t = [ordered]@{}
        foreach ($k in @('path', 'customTitle', 'sidecar', 'aiTitle', 'first')) { $t[$k] = $a.text.$k }
        $t.path = & $at $t.path
        $a.text = $t
    }
    # as the step reads its args
    $a = ConvertTo-NvJson $a -Compress | ConvertFrom-Json
    $script:NvLaAnswer = $null
    Use-NvTimeZone 'UTC' {
        Use-NvClock $script:NvLaNow {
            try {
                $r = Invoke-ChatOverlayActStep 'live-alert' $a
                $script:NvLaAnswer = [ordered]@{ done = [bool]$r.done; outcome = [string]$r.request.outcome }
            }
            catch { $script:NvLaAnswer = [ordered]@{ threw = $true } }
        }
    }
    if ($script:NvLaAnswer.Contains('threw')) { return $script:NvLaAnswer }
    $od = Join-Path $dir 'outbox'
    $rows = @(if (Test-Path -LiteralPath $od -PathType Container) {
            foreach ($f in @(Get-ChildItem -LiteralPath $od -File)) {
                $o = Read-NvJson ([IO.File]::ReadAllText($f.FullName, $u8))
                if ($o.path) { $o.path = ([string]$o.path).Replace($dir, '<d>') }
                if ($o.home) { $o.home = ([string]$o.home).Replace($dir, '<d>') }
                $o
            }
        })
    $script:NvLaAnswer['outbox'] = @($rows)
    $script:NvLaAnswer['starts'] = $script:NvLaStarts
    $script:NvLaAnswer['log'] = @($script:NvLaLog)
    $script:NvLaAnswer
}
