# tests/vectors/overlay-usage-live.ps1: native/vectors/overlay-usage-live.json (native/SPEC.md 6.1).
# Usage's asks (native/overlay/collect/src/host/usage.rs): Update-ChatOverlayUsage
# asking through its four fetch seams - Claude's endpoint
# ($script:ChatOverlayUsageSeam), gh ($script:ChatOverlayCopilotSeam),
# codex app-server ($script:ChatOverlayCodexUsageSeam) and agy
# ($script:ChatOverlayAgyUsageSeam) - pass after pass on
# one context, with Request-ChatOverlayUsageRefresh and the cycle's statuses,
# usageWhy, liveHold and refresh note. The network is never asked.
# A config with an antigravityUsage key (true or false) adds the asked flag
# and the state of Antigravity's ask to each pass's answer; one without
# it is the answer these cases always had.
#
# A pass is {now, busy, codexBusy, refresh, files, claude, copilot, codex,
# antigravity}:
# each provider's answer in the shape the host's usage fetch gives
# (native/overlay/collect/src/usage_fetch), which the seams give back as the fetch's;
# a provider asked with no answer scripted fails the generator. files as
# overlay-usage-files.ps1 writes them - the login's .credentials.json,
# whose write time alone the asks look at, and Codex's rollouts, whose
# newest's write time is the busy cadence's. Korea Standard Time. Times in
# answers are UTC 'o'; usage entries carry epoch ms, their home '@'-relative.

function ConvertFrom-NvOverlayUsageLiveUtc([string]$S) {
    return [datetime]::Parse($S, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
}

function ConvertTo-NvOverlayUsageLiveO($T) {
    # a local time as UTC 'o'; MinValue, as $null, is none
    if ($null -eq $T -or $T -isnot [datetime] -or $T -eq [datetime]::MinValue) { return $null }
    return $T.ToUniversalTime().ToString('o', $script:NvInv)
}

function ConvertFrom-NvOverlayUsageLiveWindows($Ws) {
    # the step's windows as the fetches make them
    return @(foreach ($w in @($Ws)) {
            if ($null -eq $w) { continue }
            [pscustomobject]@{ Label = [string]$w.label; Percent = [double]$w.percent; Severity = [string]$w.severity
                ResetsAt = $(if ($w.resetsAt) { ConvertFrom-NvOverlayUsageLiveUtc ([string]$w.resetsAt) } else { $null })
            }
        })
}

function Get-NvOverlayUsageLiveAnswer([string]$K) {
    # a seam's fetch: the pass's answer for $K, as the fetch gives it back
    $script:NvUsageLive.Asked[$K] = $true
    $pass = $script:NvUsageLive.Pass
    $a = $pass.PSObject.Properties[$K]
    if (-not $a -or $null -eq $a.Value) { throw "pass at $($pass.now): $K asked, no answer scripted" }
    $a = $a.Value
    $r = @{ Ok = [bool]$a.ok; Windows = @(ConvertFrom-NvOverlayUsageLiveWindows $a.windows); Why = $(if ($null -ne $a.why) { [string]$a.why } else { $null }) }
    switch ($K) {
        'claude' { $r.Status = [int]$a.status; $r.RetryAfter = $(if ($null -ne $a.retryAfter) { [double]$a.retryAfter } else { $null }); $r.Auth = [bool]$a.auth }
        'copilot' { $r.Quiet = [bool]$a.quiet }
        'antigravity' { $r.Quiet = [bool]$a.quiet }
        'codex' { $r.PlanType = $(if ($a.planType) { [string]$a.planType } else { $null }); $r.Quiet = [bool]$a.quiet }
    }
    return $r
}

function New-NvOverlayUsageLiveCase([string]$Name, $Config, $Passes) {
    return [ordered]@{ name = $Name; input = [ordered]@{ zone = 'Korea Standard Time'; off = 540; config = $Config; passes = $Passes } }
}

Register-NvVector -Name 'overlay-usage-live' -About 'Usage''s asks (native/overlay/collect/src/host/usage.rs), golden: Update-ChatOverlayUsage through its four fetch seams, pass after pass on one context (ClaudeHome <data>\claude, CodexHome <data>\codex, config the flags and usageSeconds),Request-ChatOverlayUsageRefresh where a pass has refresh, then the cycle''s statuses, usageWhy, liveHold and refresh note. A pass is {now, busy, codexBusy, refresh, files, claude, copilot, codex, antigravity}: each provider''s answer as the usage step sends it ({ok, status, windows, why, retryAfter, auth} for Claude, {ok, windows, why, quiet} for Copilot and Antigravity, {ok, windows, planType, why, quiet} for Codex). Each pass answers which were asked, each provider''s state (times UTC ''o'', a hold of MinValue null), the note, usageWhy, liveHold, the lines logged, and the usage entries with their statuses, home ''@''-relative. Antigravity''s asked flag and state are in the answer only where the config has an antigravityUsage key.' -Cases {
    $on = [ordered]@{ liveUsage = $true; codexUsage = $true; copilotUsage = $true; usageSeconds = 300 }
    $claudeOnly = [ordered]@{ liveUsage = $true; codexUsage = $false; copilotUsage = $false; usageSeconds = 300 }
    $codexOnly = [ordered]@{ liveUsage = $false; codexUsage = $true; copilotUsage = $false; usageSeconds = 300 }
    $t0 = '2026-10-20T03:00:00Z'
    $w5 = { param($p, $reset) [ordered]@{ label = '5h'; percent = $p; resetsAt = $reset; severity = 'normal' } }
    $ok = { param($p) [ordered]@{ ok = $true; status = 200; windows = @((& $w5 $p '2026-10-20T06:00:00.0000000Z')); why = $null; retryAfter = $null; auth = $false } }
    $r429 = { param($ra) [ordered]@{ ok = $false; status = 429; windows = @(); why = 'the usage endpoint answered 429'; retryAfter = $ra; auth = $false } }
    $auth = [ordered]@{ ok = $false; status = 401; windows = @(); why = 'the usage endpoint answered 401'; retryAfter = $null; auth = $true }
    $cred = { param($mtime) [ordered]@{ path = '@/claude/.credentials.json'; text = '{}'; mtime = $mtime } }
    $cxOk = [ordered]@{ ok = $true; windows = @([ordered]@{ label = '5h'; percent = 40; resetsAt = '2026-10-20T07:00:00.0000000Z'; severity = '' }); planType = 'plus'; why = $null; quiet = $false }
    $cxQuiet = [ordered]@{ ok = $false; windows = @(); planType = $null; why = 'no codex here'; quiet = $true }
    $cxFail = [ordered]@{ ok = $false; windows = @(); planType = $null; why = 'codex app-server: no answer in 15 s'; quiet = $false }
    $gOk = [ordered]@{ ok = $true; windows = @([ordered]@{ label = 'premium'; percent = 12.5; resetsAt = '2026-11-01T00:00:00.0000000Z'; severity = '' }); why = $null; quiet = $false }
    $gQuiet = [ordered]@{ ok = $false; windows = @(); why = 'no GitHub CLI'; quiet = $true }
    $agOnly = [ordered]@{ liveUsage = $false; codexUsage = $false; copilotUsage = $false; antigravityUsage = $true; usageSeconds = 300 }
    $agOff = [ordered]@{ liveUsage = $true; codexUsage = $false; copilotUsage = $false; antigravityUsage = $false; usageSeconds = 300 }
    $agAll = [ordered]@{ liveUsage = $true; codexUsage = $true; copilotUsage = $true; antigravityUsage = $true; usageSeconds = 300 }
    $agWeek = { param($p, $reset) [ordered]@{ ok = $true; windows = @([ordered]@{ label = 'week'; percent = $p; resetsAt = $reset; severity = '' }); why = $null; quiet = $false } }
    $agFail = [ordered]@{ ok = $false; windows = @(); why = 'agy exited 1'; quiet = $false }
    $agQuiet = [ordered]@{ ok = $false; windows = @(); why = 'no agy CLI'; quiet = $true }

    # --- Claude ---------------------------------------------------------------
    New-NvOverlayUsageLiveCase 'an answer, then the idle cadence and the busy one' $claudeOnly @(
        [ordered]@{ now = $t0; claude = (& $ok 40) },
        [ordered]@{ now = '2026-10-20T03:05:00Z' },
        [ordered]@{ now = '2026-10-20T03:05:00Z'; busy = $true; claude = (& $ok 42) },
        [ordered]@{ now = '2026-10-20T03:14:59Z' },
        [ordered]@{ now = '2026-10-20T03:20:00Z'; claude = (& $ok 44) })
    New-NvOverlayUsageLiveCase 'a 429 with Retry-After: held as long as it says' $claudeOnly @(
        [ordered]@{ now = $t0; claude = (& $r429 90) },
        [ordered]@{ now = '2026-10-20T03:01:00Z' },
        [ordered]@{ now = '2026-10-20T03:01:10Z'; refresh = $true },
        [ordered]@{ now = '2026-10-20T03:15:01Z'; claude = (& $ok 50) })
    New-NvOverlayUsageLiveCase 'a 429 with a short Retry-After waits a minute' $claudeOnly @(
        [ordered]@{ now = $t0; claude = (& $r429 12.5) },
        [ordered]@{ now = '2026-10-20T03:16:00Z'; claude = (& $ok 50) })
    New-NvOverlayUsageLiveCase 'a 429 without Retry-After backs off 5, then 10 minutes' $claudeOnly @(
        [ordered]@{ now = $t0; claude = (& $r429 $null) },
        [ordered]@{ now = '2026-10-20T03:15:00Z'; claude = (& $r429 $null) },
        [ordered]@{ now = '2026-10-20T03:24:59Z'; busy = $true },
        [ordered]@{ now = '2026-10-20T03:25:00Z'; busy = $true; claude = (& $ok 30) })
    New-NvOverlayUsageLiveCase 'another failure backs off 2 minutes' $claudeOnly @(
        [ordered]@{ now = $t0; claude = [ordered]@{ ok = $false; status = 500; windows = @(); why = 'the usage endpoint answered 500'; retryAfter = $null; auth = $false } },
        [ordered]@{ now = '2026-10-20T03:15:00Z'; claude = (& $ok 30) })
    New-NvOverlayUsageLiveCase 'a refusal for the login waits for it to change' $claudeOnly @(
        [ordered]@{ now = $t0; files = @((& $cred '2026-10-19T00:00:00Z')); claude = $auth },
        [ordered]@{ now = '2026-10-20T03:05:05Z'; busy = $true },
        [ordered]@{ now = '2026-10-20T03:05:10Z'; busy = $true; files = @((& $cred '2026-10-20T03:05:07Z')); claude = (& $ok 60) })
    New-NvOverlayUsageLiveCase 'a refusal for the login, the login unchanged' $claudeOnly @(
        [ordered]@{ now = $t0; files = @((& $cred '2026-10-19T00:00:00Z')); claude = $auth },
        [ordered]@{ now = '2026-10-20T03:09:59Z'; busy = $true },
        [ordered]@{ now = '2026-10-20T03:10:00Z'; busy = $true; claude = $auth })
    New-NvOverlayUsageLiveCase 'asked again 5 s after a window resets' $claudeOnly @(
        [ordered]@{ now = $t0; claude = [ordered]@{ ok = $true; status = 200; windows = @((& $w5 97 '2026-10-20T03:02:00.0000000Z')); why = $null; retryAfter = $null; auth = $false } },
        [ordered]@{ now = '2026-10-20T03:02:04Z' },
        [ordered]@{ now = '2026-10-20T03:02:05Z'; claude = (& $ok 3) })

    # --- the refresh button -----------------------------------------------------
    New-NvOverlayUsageLiveCase 'the refresh button: just asked, then asked and checked' $claudeOnly @(
        [ordered]@{ now = $t0; claude = (& $ok 40) },
        [ordered]@{ now = '2026-10-20T03:00:10Z'; refresh = $true },
        [ordered]@{ now = '2026-10-20T03:00:30Z'; refresh = $true; claude = (& $ok 41) },
        [ordered]@{ now = '2026-10-20T03:00:39Z' },
        [ordered]@{ now = '2026-10-20T03:00:40Z' })
    New-NvOverlayUsageLiveCase 'the refresh button: a refusal says itself' $claudeOnly @(
        [ordered]@{ now = $t0; claude = (& $ok 40) },
        [ordered]@{ now = '2026-10-20T03:01:00Z'; refresh = $true; claude = [ordered]@{ ok = $false; status = 500; windows = @(); why = 'the usage endpoint answered 500'; retryAfter = $null; auth = $false } })
    New-NvOverlayUsageLiveCase 'the refresh button with live usage off' ([ordered]@{ liveUsage = $false; codexUsage = $false; copilotUsage = $false; usageSeconds = 300 }) @(
        [ordered]@{ now = $t0; refresh = $true },
        [ordered]@{ now = '2026-10-20T03:00:11Z' })

    # --- Codex and Copilot --------------------------------------------------------
    New-NvOverlayUsageLiveCase 'all three asked, Codex with its plan and home' $on @(
        [ordered]@{ now = $t0; claude = (& $ok 40); copilot = $gOk; codex = $cxOk },
        [ordered]@{ now = '2026-10-20T03:05:00Z'; codexBusy = $true; codex = $cxOk },
        [ordered]@{ now = '2026-10-20T03:15:00Z'; claude = (& $ok 41); copilot = $gOk; codex = $cxOk })
    New-NvOverlayUsageLiveCase 'quiet: no gh, no codex - nothing logged, Codex held 30 minutes' $on @(
        [ordered]@{ now = $t0; claude = (& $ok 40); copilot = $gOk; codex = $cxOk },
        [ordered]@{ now = '2026-10-20T03:15:00Z'; claude = (& $ok 41); copilot = $gQuiet; codex = $cxQuiet },
        [ordered]@{ now = '2026-10-20T03:44:59Z'; claude = (& $ok 42); copilot = $gQuiet },
        [ordered]@{ now = '2026-10-20T03:45:00Z'; codex = $cxQuiet })
    New-NvOverlayUsageLiveCase 'Codex fails: logged, backs off 2 then 4 minutes, the refresh lifts it' $on @(
        [ordered]@{ now = $t0; claude = (& $ok 40); copilot = $gOk; codex = $cxFail },
        [ordered]@{ now = '2026-10-20T03:05:00Z'; codexBusy = $true; codex = $cxFail },
        [ordered]@{ now = '2026-10-20T03:06:00Z'; refresh = $true; claude = (& $ok 41); copilot = $gOk; codex = $cxOk })
    # a rollout written inside usageSeconds is Codex at work: the busy
    # cadence; one older, the idle one. Rollouts are listed every 5 minutes,
    # so each pass here is 5 minutes or more after the last
    $rollout = { param($mtime) [ordered]@{ path = '@/codex/sessions/2026/10/20/rollout-a.jsonl'; text = ''; mtime = $mtime } }
    New-NvOverlayUsageLiveCase 'Codex: a rollout written recently is the busy cadence' $codexOnly @(
        [ordered]@{ now = $t0; files = @((& $rollout '2026-10-20T02:59:00Z')); codex = $cxOk },
        [ordered]@{ now = '2026-10-20T03:05:00Z'; files = @((& $rollout '2026-10-20T03:04:00Z')); codex = $cxOk },
        [ordered]@{ now = '2026-10-20T03:10:00Z' },
        [ordered]@{ now = '2026-10-20T03:20:00Z'; codex = $cxOk })

    # --- Antigravity ----------------------------------------------------------------
    # a weekly bucket: every 3 x usageSeconds whether busy or not, again 5 s
    # after its reset passes
    New-NvOverlayUsageLiveCase 'Antigravity: every 15 minutes, and again 5 s after a reset passes' $agOnly @(
        [ordered]@{ now = $t0; antigravity = (& $agWeek 9 '2026-10-20T03:15:30.0000000Z') },
        [ordered]@{ now = '2026-10-20T03:05:00Z'; busy = $true; codexBusy = $true },
        [ordered]@{ now = '2026-10-20T03:14:59Z' },
        [ordered]@{ now = '2026-10-20T03:15:00Z'; antigravity = (& $agWeek 10 '2026-10-20T03:17:00.0000000Z') },
        [ordered]@{ now = '2026-10-20T03:17:04Z' },
        [ordered]@{ now = '2026-10-20T03:17:05Z'; antigravity = (& $agWeek 0 '2026-10-27T03:17:00.0000000Z') })
    New-NvOverlayUsageLiveCase 'Antigravity: a bucket used up is limited, a reset passed reads empty' $agOnly @(
        [ordered]@{ now = $t0; antigravity = (& $agWeek 100 '2026-10-20T03:10:00.0000000Z') },
        [ordered]@{ now = '2026-10-20T03:09:59Z' },
        [ordered]@{ now = '2026-10-20T03:10:04Z' })
    New-NvOverlayUsageLiveCase 'Antigravity fails: logged in fixed words, held 2 then 4 minutes, the click lifts it' $agOnly @(
        [ordered]@{ now = $t0; antigravity = (& $agWeek 45 '2026-10-27T00:00:00.0000000Z') },
        [ordered]@{ now = '2026-10-20T03:15:00Z'; antigravity = $agFail },
        [ordered]@{ now = '2026-10-20T03:15:10Z'; refresh = $true },
        [ordered]@{ now = '2026-10-20T03:17:00Z' },
        [ordered]@{ now = '2026-10-20T03:30:00Z'; antigravity = $agFail },
        [ordered]@{ now = '2026-10-20T03:31:00Z'; refresh = $true; antigravity = (& $agWeek 46 '2026-10-27T00:00:00.0000000Z') })
    New-NvOverlayUsageLiveCase 'Antigravity: no agy is quiet - nothing logged, held 30 minutes' $agOnly @(
        [ordered]@{ now = $t0; antigravity = $agQuiet },
        [ordered]@{ now = '2026-10-20T03:15:00Z' },
        [ordered]@{ now = '2026-10-20T03:29:59Z' },
        [ordered]@{ now = '2026-10-20T03:30:00Z'; antigravity = $agQuiet })
    New-NvOverlayUsageLiveCase 'Antigravity off: never asked, no entry' $agOff @(
        [ordered]@{ now = $t0; claude = (& $ok 40) },
        [ordered]@{ now = '2026-10-20T03:15:00Z'; claude = (& $ok 41) })
    # --- spentAt: when usage was last spent, for the gauges of usage spent elsewhere -----
    $win = { param($label, $p, $reset) [ordered]@{ label = $label; percent = $p; resetsAt = $reset; severity = 'normal' } }
    $cl = { param($ws) [ordered]@{ ok = $true; status = 200; windows = @($ws); why = $null; retryAfter = $null; auth = $false } }
    New-NvOverlayUsageLiveCase 'spentAt: the 5h running with no figure before began 5 h before its reset; a rise, a new window or one appearing is spending, a reset to 0 and a quiet figure are not' $claudeOnly @(
        [ordered]@{ now = $t0; claude = (& $cl @((& $win '5h' 40 '2026-10-20T06:00:00.0000000Z'), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) },
        [ordered]@{ now = '2026-10-20T03:05:00Z'; busy = $true; claude = (& $cl @((& $win '5h' 40 '2026-10-20T06:00:00.0000000Z'), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) },
        [ordered]@{ now = '2026-10-20T03:10:00Z'; busy = $true; claude = (& $cl @((& $win '5h' 45 '2026-10-20T06:00:00.0000000Z'), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) },
        [ordered]@{ now = '2026-10-20T03:15:00Z'; busy = $true; claude = (& $cl @((& $win '5h' 20 '2026-10-20T06:00:00.0000000Z'), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) },
        [ordered]@{ now = '2026-10-20T06:05:00Z'; busy = $true; claude = (& $cl @((& $win '5h' 0 $null), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) },
        [ordered]@{ now = '2026-10-20T06:10:00Z'; busy = $true; claude = (& $cl @((& $win '5h' 3 '2026-10-20T11:10:00.0000000Z'), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) },
        [ordered]@{ now = '2026-10-20T06:15:00Z'; busy = $true; claude = (& $cl @((& $win '5h' 3 '2026-10-20T11:10:00.0000000Z'), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'), (& $win 'Opus week' 5 '2026-10-25T00:00:00.0000000Z'))) })
    New-NvOverlayUsageLiveCase 'spentAt: an idle 5h with no figure before has none, and a window begun by use (a later reset) is spending' $claudeOnly @(
        [ordered]@{ now = $t0; claude = (& $cl @((& $win '5h' 0 $null), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) },
        [ordered]@{ now = '2026-10-20T03:05:00Z'; busy = $true; claude = (& $cl @((& $win '5h' 0 $null), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) },
        [ordered]@{ now = '2026-10-20T03:10:00Z'; busy = $true; claude = (& $cl @((& $win '5h' 0 '2026-10-20T08:00:00.0000000Z'), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) },
        [ordered]@{ now = '2026-10-20T03:15:00Z'; busy = $true; claude = (& $cl @((& $win '5h' 2 '2026-10-20T08:15:00.0000000Z'), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) })
    New-NvOverlayUsageLiveCase 'spentAt: the same percent with a reset more than a minute later is a new window begun by use; 30 s later is the endpoint rounding' $claudeOnly @(
        [ordered]@{ now = $t0; claude = (& $cl @((& $win '5h' 3 '2026-10-20T06:00:00.0000000Z'), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) },
        [ordered]@{ now = '2026-10-20T03:05:00Z'; busy = $true; claude = (& $cl @((& $win '5h' 3 '2026-10-20T06:00:30.0000000Z'), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) },
        [ordered]@{ now = '2026-10-20T06:10:00Z'; busy = $true; claude = (& $cl @((& $win '5h' 3 '2026-10-20T11:10:00.0000000Z'), (& $win 'week' 10 '2026-10-25T00:00:00.0000000Z'))) })
    New-NvOverlayUsageLiveCase 'spentAt: Antigravity has none until a bucket rises, then keeps it' $agOnly @(
        [ordered]@{ now = $t0; antigravity = (& $agWeek 9 '2026-10-27T00:00:00.0000000Z') },
        [ordered]@{ now = '2026-10-20T03:15:00Z'; antigravity = (& $agWeek 9 '2026-10-27T00:00:00.0000000Z') },
        [ordered]@{ now = '2026-10-20T03:30:00Z'; antigravity = (& $agWeek 12 '2026-10-27T00:00:00.0000000Z') },
        [ordered]@{ now = '2026-10-20T03:45:00Z'; antigravity = (& $agWeek 12 '2026-10-27T00:00:00.0000000Z') })
    New-NvOverlayUsageLiveCase 'all four asked: Antigravity last, with its status' $agAll @(
        [ordered]@{ now = $t0; claude = (& $ok 40); copilot = $gOk; codex = $cxOk; antigravity = (& $agWeek 9 '2026-10-27T00:00:00.0000000Z') },
        [ordered]@{ now = '2026-10-20T03:15:00Z'; claude = (& $ok 41); copilot = $gOk; codex = $cxOk; antigravity = $agFail })
} -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    $passes = @($In.passes)
    # the seams' pass and what they were asked, and the lines logged
    $script:NvUsageLive = @{ Pass = $null; Asked = @{}; Log = (New-Object System.Collections.Generic.List[string]) }
    function Write-ChatOverlayLog { param($Message, [switch]$Always) $script:NvUsageLive.Log.Add([string]$Message) }
    $was = @{ Claude = $script:ChatOverlayUsageSeam; Copilot = $script:ChatOverlayCopilotSeam; Codex = $script:ChatOverlayCodexUsageSeam; Agy = $script:ChatOverlayAgyUsageSeam }
    # Antigravity's ask and its state are in the answer where the config names the flag
    $hasAg = [bool]$In.config.PSObject.Properties['antigravityUsage']
    try {
        $script:ChatOverlayUsageSeam = { Get-NvOverlayUsageLiveAnswer 'claude' }
        $script:ChatOverlayCopilotSeam = { Get-NvOverlayUsageLiveAnswer 'copilot' }
        $script:ChatOverlayCodexUsageSeam = { param($h) Get-NvOverlayUsageLiveAnswer 'codex' }
        $script:ChatOverlayAgyUsageSeam = { Get-NvOverlayUsageLiveAnswer 'antigravity' }
        Use-NvCulture 'en-US' {
            Use-NvTimeZone ([string]$In.zone) {
                Use-NvClock ([string]$passes[0].now) {
                    $ctx = New-ChatOverlayContext -ClaudeHome (Join-Path $data 'claude') -CodexHome (Join-Path $data 'codex')
                    $ctx.Config = [pscustomobject]@{ liveUsage = [bool]$In.config.liveUsage; codexUsage = [bool]$In.config.codexUsage; copilotUsage = [bool]$In.config.copilotUsage; antigravityUsage = [bool]$In.config.antigravityUsage; usageSeconds = [double]$In.config.usageSeconds }
                    $out = New-Object System.Collections.Generic.List[object]
                    $rel = { param($h) if ($h -and ([string]$h).StartsWith($data, [StringComparison]::OrdinalIgnoreCase)) { '@' + ([string]$h).Substring($data.Length).Replace('\', '/') } else { $h } }
                    foreach ($p in $passes) {
                        Set-NvClock ([string]$p.now)
                        $now = Get-Date
                        $script:NvUsageLive.Pass = $p
                        $script:NvUsageLive.Asked.Clear()
                        $script:NvUsageLive.Log.Clear()
                        $asked = $script:NvUsageLive.Asked
                        $flag = { param($k) [bool]($p.PSObject.Properties[$k] -and $p.$k) }
                        if ($p.PSObject.Properties['files']) { Write-NvOverlayUsageFiles $p.files $data }
                        if (& $flag 'refresh') { Request-ChatOverlayUsageRefresh $ctx }
                        $usage = @(Update-ChatOverlayUsage $ctx (& $flag 'busy') -CodexBusy (& $flag 'codexBusy'))
                        # --- from Invoke-ChatOverlayCycle -----------------------
                        $short = Get-ChatOverlayRefreshNote $ctx.Refresh $ctx.Live $now
                        foreach ($u in $usage) {
                            $u.status = switch ($u.provider) {
                                'Claude' { Get-ChatOverlayUsageStatus $u ([bool]$ctx.Fetch) $short $(if ($ctx.HoldKind) { $ctx.HoldUntil } else { $null }) $now }
                                'Copilot' { Get-ChatOverlayUsageStatus $u ([bool]$ctx.CopilotFetch) $null $null $now }
                                'Codex' { Get-ChatOverlayUsageStatus $u ([bool]$ctx.CodexFetch) $null $(if ($ctx.CodexWhy) { $ctx.CodexHoldUntil } else { $null }) $now }
                                'Antigravity' { Get-ChatOverlayUsageStatus $u ([bool]$ctx.AgyFetch) $null $(if ($ctx.AgyWhy) { $ctx.AgyHoldUntil } else { $null }) $now }
                            }
                            $u.home = & $rel $u.home
                        }
                        $row = [ordered]@{}
                        $row.asked = [ordered]@{ claude = [bool]$asked['claude']; copilot = [bool]$asked['copilot']; codex = [bool]$asked['codex'] }
                        if ($hasAg) { $row.asked.antigravity = [bool]$asked['antigravity'] }
                        $row.claude = [ordered]@{ triedAt = (ConvertTo-NvOverlayUsageLiveO $ctx.LiveTriedAt); holdUntil = (ConvertTo-NvOverlayUsageLiveO $ctx.HoldUntil)
                            holdKind = $(if ($ctx.HoldKind) { [string]$ctx.HoldKind } else { $null }); why = $ctx.LiveWhy; fails = [int]$ctx.LiveFails; authHeld = [bool]$ctx.AuthStamp
                        }
                        $row.codex = [ordered]@{ triedAt = (ConvertTo-NvOverlayUsageLiveO $ctx.CodexTriedAt); holdUntil = (ConvertTo-NvOverlayUsageLiveO $ctx.CodexHoldUntil); why = $ctx.CodexWhy; fails = [int]$ctx.CodexFails }
                        $row.copilot = [ordered]@{ triedAt = (ConvertTo-NvOverlayUsageLiveO $ctx.CopilotTriedAt); why = $ctx.CopilotWhy }
                        if ($hasAg) { $row.antigravity = [ordered]@{ triedAt = (ConvertTo-NvOverlayUsageLiveO $ctx.AgyTriedAt); holdUntil = (ConvertTo-NvOverlayUsageLiveO $ctx.AgyHoldUntil); why = $ctx.AgyWhy; fails = [int]$ctx.AgyFails } }
                        $row.note = $short
                        $row.usageWhy = $(if ($ctx.Config.liveUsage) { $ctx.LiveWhy } else { $null })
                        $row.liveHold = $(if ($ctx.HoldKind -eq 'server' -and $ctx.HoldUntil -gt $now) { ConvertTo-ChatOverlayMs $ctx.HoldUntil } else { $null })
                        $row.logs = @($script:NvUsageLive.Log)
                        $row.usage = @($usage)
                        $out.Add($row)
                    }
                    return , $out.ToArray()
                }
            }
        }
    }
    finally {
        $script:ChatOverlayUsageSeam = $was.Claude
        $script:ChatOverlayCopilotSeam = $was.Copilot
        $script:ChatOverlayCodexUsageSeam = $was.Codex
        $script:ChatOverlayAgyUsageSeam = $was.Agy
        $script:NvUsageLive = $null
    }
}
