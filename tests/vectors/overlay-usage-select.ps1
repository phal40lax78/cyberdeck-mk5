# tests/vectors/overlay-usage-select.ps1: native/vectors/overlay-usage-select.json (native/SPEC.md 6.1).
# Usage's passes (native/overlay/collect/src/usage.rs): Update-ChatOverlayUsage
# on a context that asks nothing (NoFetch), then the cycle's usageText and
# status lines (Invoke-ChatOverlayCycle), pass after pass on one context.
#
# The cache is <data>\claude\.claude.json, the rollouts under
# <data>\codex\sessions. A pass is {now, files, set}: files as
# overlay-usage-files.ps1 writes them, set what the asks would have left
# in the context - live, liveWhy, hold, asking, refresh, codexLive,
# codexWhy, codexHold, copilot, agy, agyWhy, agyHold - which the Rust runner takes from the
# answer's live entries, usageWhy and statuses, as the shadow takes them
# from PowerShell's snapshot. Korea Standard Time, and Pacific across the
# 2026 fall-back. Times in set are UTC; answers carry epoch ms.

function ConvertFrom-NvOverlayUsageUtc([string]$S) {
    return [datetime]::Parse($S, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
}

function ConvertFrom-NvOverlayUsageFigure($F, [string]$CxHome) {
    # a figure an ask would have left: {at, windows: [{label, percent, resetsAt, severity}]}
    if ($null -eq $F) { return $null }
    $ws = @(foreach ($w in @($F.windows)) {
            [pscustomobject]@{ Label = [string]$w.label; Percent = [double]$w.percent; Severity = [string]$w.severity
                ResetsAt = $(if ($w.resetsAt) { ConvertFrom-NvOverlayUsageUtc ([string]$w.resetsAt) } else { $null })
            }
        })
    $o = [pscustomobject]@{ Windows = $ws; At = (ConvertFrom-NvOverlayUsageUtc ([string]$F.at)) }
    if ($CxHome) { $o | Add-Member -NotePropertyName Plan -NotePropertyValue $null; $o | Add-Member -NotePropertyName Home -NotePropertyValue $CxHome }
    return $o
}

function Set-NvOverlayUsageCtx($Ctx, $S, [datetime]$Now) {
    $has = { param($k) $null -ne $S.PSObject.Properties[$k] }
    if (& $has 'live') { $Ctx.Live = ConvertFrom-NvOverlayUsageFigure $S.live }
    if (& $has 'liveWhy') { $Ctx.LiveWhy = $S.liveWhy }
    if (& $has 'hold') {
        $Ctx.HoldKind = [string]$S.hold.kind
        $Ctx.HoldUntil = ConvertFrom-NvOverlayUsageUtc ([string]$S.hold.until)
    }
    if (& $has 'asking') { $Ctx.Fetch = $(if ($S.asking) { @{ Task = [pscustomobject]@{ IsCompleted = $false } } } else { $null }) }
    if (& $has 'refresh') {
        $r = $S.refresh
        $Ctx.Refresh = @{ Kind = [string]$r.kind; At = $Now.AddSeconds(-[int]$r.ago); Ok = [bool]$r.ok
            Done = $(if ($null -ne $r.doneAgo) { $Now.AddSeconds(-[int]$r.doneAgo) } else { $null })
        }
    }
    if (& $has 'codexLive') { $Ctx.CodexLive = ConvertFrom-NvOverlayUsageFigure $S.codexLive 'C:\u\.codex' }
    if (& $has 'codexWhy') { $Ctx.CodexWhy = $S.codexWhy }
    if (& $has 'codexHold') { $Ctx.CodexHoldUntil = ConvertFrom-NvOverlayUsageUtc ([string]$S.codexHold) }
    if (& $has 'copilot') { $Ctx.Copilot = ConvertFrom-NvOverlayUsageFigure $S.copilot }
    if (& $has 'agy') { $Ctx.AgyLive = ConvertFrom-NvOverlayUsageFigure $S.agy }
    if (& $has 'agyWhy') { $Ctx.AgyWhy = $S.agyWhy }
    if (& $has 'agyHold') { $Ctx.AgyHoldUntil = ConvertFrom-NvOverlayUsageUtc ([string]$S.agyHold) }
}

function New-NvOverlayUsageSelectCase([string]$Name, $Config, $Passes, [System.Collections.IDictionary]$More) {
    $in = [ordered]@{ zone = 'Korea Standard Time'; off = 540 }
    if ($More) { foreach ($k in $More.Keys) { $in[$k] = $More[$k] } }
    $in['config'] = $Config
    $in['passes'] = $Passes
    return [ordered]@{ name = $Name; input = $in }
}

Register-NvVector -Name 'overlay-usage-select' -About 'Usage''s passes (native/overlay/collect/src/usage.rs), golden: Update-ChatOverlayUsage on a context that asks nothing (NoFetch), its ClaudeHome <data>\claude and CodexHome <data>\codex, config the flags, then the cycle''s usageText and statuses, pass after pass. A pass is {now, files, set}: files written as overlay-usage-files writes them, then set what the asks would have left (live, liveWhy, hold, asking, refresh, codexLive, codexWhy, codexHold, copilot, agy, agyWhy, agyHold; times UTC). Each pass answers {usage, usageText, usageWhy, error}, error whether Update-ChatOverlayUsage threw. zone a Windows id; off its offset in minutes, or change {at, before, after} where it moves. The Rust runner takes the live entries, usageWhy and statuses from the answer, as the shadow takes them from PowerShell''s snapshot.' -Cases {
    $on = [ordered]@{ liveUsage = $true; codexUsage = $true; copilotUsage = $true }
    $now = '2026-10-20T03:00:00Z'
    $cachePath = '@/claude/.claude.json'
    $rollA = '@/codex/sessions/2026/10/20/rollout-a.jsonl'
    $rollB = '@/codex/sessions/2026/10/20/rollout-b.jsonl'
    $util = [ordered]@{ limits = @(
            [ordered]@{ kind = 'session'; percent = 40; resets_at = '2026-10-20T05:59:59.855Z'; severity = 'normal' },
            [ordered]@{ kind = 'weekly_all'; percent = 12.4; resets_at = '2026-10-24T00:00:00Z' },
            [ordered]@{ kind = 'weekly_scoped'; percent = 0; scope = [ordered]@{ model = [ordered]@{ display_name = 'Opus' } } }
        ) }
    $cache = [ordered]@{ path = $cachePath; text = (Get-NvOverlayUsageCache ([ordered]@{ utilization = $util; fetchedAtMs = 1792464780000 })); mtime = '2026-10-20T02:53:00Z' }
    $live = { param($at, $p) [ordered]@{ at = $at; windows = @(
                [ordered]@{ label = '5h'; percent = $p; resetsAt = '2026-10-20T06:00:00Z'; severity = 'normal' },
                [ordered]@{ label = 'week'; percent = 13; resetsAt = '2026-10-24T00:00:00Z'; severity = '' }) } }
    $rollout = { param($path, $at, $p5, $mtime) [ordered]@{ path = $path; lines = @((Get-NvOverlayUsageRollout $at (Get-NvOverlayUsageLimits $p5 20))); mtime = $mtime } }

    # --- which figure is shown --------------------------------------------
    New-NvOverlayUsageSelectCase 'nothing to show' $on @([ordered]@{ now = $now })
    New-NvOverlayUsageSelectCase 'the cache alone' $on @([ordered]@{ now = $now; files = @($cache) })
    New-NvOverlayUsageSelectCase 'a live figure newer than the cache' $on @([ordered]@{ now = $now; files = @($cache); set = [ordered]@{ live = (& $live '2026-10-20T02:58:00Z' 42) } })
    New-NvOverlayUsageSelectCase 'the cache newer than the live figure' $on @([ordered]@{ now = $now; files = @($cache); set = [ordered]@{ live = (& $live '2026-10-20T02:50:00Z' 39) } })
    New-NvOverlayUsageSelectCase 'a live figure and no cache' $on @([ordered]@{ now = $now; set = [ordered]@{ live = (& $live '2026-10-20T02:40:00Z' 42) } })
    New-NvOverlayUsageSelectCase 'live usage off: the cache, and no why' ([ordered]@{ liveUsage = $false; codexUsage = $true; copilotUsage = $true }) @(
        [ordered]@{ now = $now; files = @($cache); set = [ordered]@{ live = (& $live '2026-10-20T02:58:00Z' 42); liveWhy = 'the usage endpoint answered 500' } })

    # --- the status at the end of the line ----------------------------------
    New-NvOverlayUsageSelectCase 'a wait the endpoint named' $on @([ordered]@{ now = $now; files = @($cache); set = [ordered]@{
                liveWhy = 'rate-limited until 12:30'; hold = [ordered]@{ kind = 'server'; until = '2026-10-20T03:30:00Z' } } })
    New-NvOverlayUsageSelectCase 'a why with its wait over' $on @([ordered]@{ now = $now; files = @($cache); set = [ordered]@{
                liveWhy = 'the usage endpoint answered 500'; hold = [ordered]@{ kind = 'backoff'; until = '2026-10-20T02:59:00Z' } } })
    New-NvOverlayUsageSelectCase 'asking' $on @([ordered]@{ now = $now; files = @($cache); set = [ordered]@{ asking = $true } })
    New-NvOverlayUsageSelectCase 'the refresh button: just asked' $on @([ordered]@{ now = $now; files = @($cache); set = [ordered]@{ refresh = [ordered]@{ kind = 'recent'; ago = 2; doneAgo = $null; ok = $false } } })
    New-NvOverlayUsageSelectCase 'the refresh button: checked, the cache newer' $on @([ordered]@{ now = $now; files = @($cache); set = [ordered]@{
                live = (& $live '2026-10-20T02:50:00Z' 39); refresh = [ordered]@{ kind = 'asked'; ago = 5; doneAgo = 3; ok = $true } } })
    New-NvOverlayUsageSelectCase 'old figures' $on @([ordered]@{ now = $now; files = @(
                [ordered]@{ path = $cachePath; text = (Get-NvOverlayUsageCache ([ordered]@{ utilization = [ordered]@{ five_hour = [ordered]@{ utilization = 3 } }; fetchedAtMs = 1792206000000 })); mtime = '2026-10-17T03:00:00Z' },
                (& $rollout $rollA '2026-10-12T01:00:00.000Z' 75 '2026-10-12T02:00:00Z')) })

    # --- what a window shows -------------------------------------------------
    New-NvOverlayUsageSelectCase 'a reset passed reads empty, a block limits a cached window' $on @([ordered]@{ now = $now; files = @(
                [ordered]@{ path = $cachePath; text = (Get-NvOverlayUsageCache ([ordered]@{ utilization = [ordered]@{ limits = @(
                                    [ordered]@{ kind = 'session'; percent = 97; resets_at = '2026-10-20T02:30:00Z' },
                                    [ordered]@{ kind = 'weekly_all'; percent = 50; resets_at = '2026-10-24T00:00:00Z' },
                                    [ordered]@{ kind = 'weekly_scoped'; percent = 80.5; scope = [ordered]@{ model = [ordered]@{ display_name = 'Opus' } } }) }; fetchedAtMs = 1792464780000 })); mtime = '2026-10-20T02:53:00Z' },
                (& $rollout $rollA '2026-10-20T02:00:00.000Z' 99.5 '2026-10-20T02:00:00Z')) }) ([ordered]@{
            blocks = [ordered]@{ 'claude|C:\code' = [ordered]@{ until = '2026-10-20T05:00:00Z'; type = 'weekly_all' }; 'codex' = [ordered]@{ until = '2026-10-20T04:00:00Z'; type = 'five_hour' }; 'claude|C:\old' = [ordered]@{ until = $null; type = 'session' } }
        })

    # --- Codex and Copilot ---------------------------------------------------
    $cxLive = [ordered]@{ at = '2026-10-20T02:59:00Z'; windows = @([ordered]@{ label = '5h'; percent = 7; resetsAt = '2026-10-20T06:00:00Z'; severity = '' }) }
    New-NvOverlayUsageSelectCase 'Codex: its live answer newer than the rollout' $on @([ordered]@{ now = $now; files = @((& $rollout $rollA '2026-10-20T02:00:00.000Z' 30 '2026-10-20T02:00:00Z')); set = [ordered]@{ codexLive = $cxLive; codexWhy = $null } })
    New-NvOverlayUsageSelectCase 'Codex: the rollout newer than its live answer' $on @([ordered]@{ now = $now; files = @((& $rollout $rollA '2026-10-20T02:59:30.000Z' 30 '2026-10-20T02:59:30Z')); set = [ordered]@{ codexLive = $cxLive } })
    New-NvOverlayUsageSelectCase 'Codex: live off, the rollout alone' ([ordered]@{ liveUsage = $true; codexUsage = $false; copilotUsage = $false }) @(
        [ordered]@{ now = $now; files = @((& $rollout $rollA '2026-10-20T02:00:00.000Z' 30 '2026-10-20T02:00:00Z')); set = [ordered]@{ codexLive = $cxLive; copilot = $cxLive } })
    New-NvOverlayUsageSelectCase 'Copilot on, after Claude and Codex' $on @([ordered]@{ now = $now; files = @($cache); set = [ordered]@{
                copilot = [ordered]@{ at = '2026-10-20T02:45:00Z'; windows = @([ordered]@{ label = 'premium'; percent = 64.5; resetsAt = '2026-11-01T00:00:00Z'; severity = '' }) }; codexLive = $cxLive } })

    # --- Antigravity ---------------------------------------------------------------
    $agOn = [ordered]@{ liveUsage = $true; codexUsage = $true; copilotUsage = $true; antigravityUsage = $true }
    $agLive = [ordered]@{ at = '2026-10-20T02:55:00Z'; windows = @([ordered]@{ label = 'week'; percent = 9.271842241287231; resetsAt = '2026-10-24T08:12:00Z'; severity = '' }) }
    $agFull = [ordered]@{ at = '2026-10-20T02:55:00Z'; windows = @([ordered]@{ label = 'week'; percent = 100; resetsAt = '2026-10-24T08:12:00Z'; severity = '' }) }
    New-NvOverlayUsageSelectCase 'Antigravity on: last, after Claude, Codex and Copilot' $agOn @([ordered]@{ now = $now; files = @($cache); set = [ordered]@{
                copilot = [ordered]@{ at = '2026-10-20T02:45:00Z'; windows = @([ordered]@{ label = 'premium'; percent = 64.5; resetsAt = '2026-11-01T00:00:00Z'; severity = '' }) }; codexLive = $cxLive; agy = $agLive } })
    New-NvOverlayUsageSelectCase 'Antigravity: a bucket used up is limited' $agOn @([ordered]@{ now = $now; set = [ordered]@{ agy = $agFull } })
    New-NvOverlayUsageSelectCase 'Antigravity off: its figure is not shown' ([ordered]@{ liveUsage = $true; codexUsage = $true; copilotUsage = $true; antigravityUsage = $false }) @([ordered]@{ now = $now; files = @($cache); set = [ordered]@{ agy = $agLive } })
    New-NvOverlayUsageSelectCase 'Antigravity: its status retrying, then failed with the wait over' $agOn @(
        [ordered]@{ now = $now; set = [ordered]@{ agy = $agLive; agyWhy = 'agy exited 1'; agyHold = '2026-10-20T03:02:00Z' } },
        [ordered]@{ now = '2026-10-20T03:03:00Z' })

    # --- the cadences ----------------------------------------------------------
    $cache55 = [ordered]@{ path = $cachePath; text = (Get-NvOverlayUsageCache ([ordered]@{ utilization = [ordered]@{ five_hour = [ordered]@{ utilization = 55 } }; fetchedAtMs = 1792465210000 })); mtime = '2026-10-20T03:00:10Z' }
    New-NvOverlayUsageSelectCase 'the cache looked at every 30 s' $on @(
        [ordered]@{ now = $now; files = @($cache) },
        [ordered]@{ now = '2026-10-20T03:00:20Z'; files = @($cache55) },
        [ordered]@{ now = '2026-10-20T03:00:31Z' })
    New-NvOverlayUsageSelectCase 'a new rollout waits for the 5-minute list' $on @(
        [ordered]@{ now = $now; files = @((& $rollout $rollA '2026-10-20T02:00:00.000Z' 10 '2026-10-20T02:00:00Z')) },
        [ordered]@{ now = '2026-10-20T03:01:00Z'; files = @((& $rollout $rollB '2026-10-20T03:00:30.000Z' 30 '2026-10-20T03:00:30Z')) },
        [ordered]@{ now = '2026-10-20T03:05:00Z' },
        [ordered]@{ now = '2026-10-20T03:05:20Z'; files = @((& $rollout $rollB '2026-10-20T03:05:10.000Z' 35 '2026-10-20T03:05:10Z')) },
        [ordered]@{ now = '2026-10-20T03:05:31Z' })
    $bad = [ordered]@{ path = $cachePath; text = (Get-NvOverlayUsageCache ([ordered]@{ utilization = [ordered]@{ five_hour = [ordered]@{ utilization = 'lots' } }; fetchedAtMs = 1792464780000 })); mtime = '2026-10-20T02:53:00Z' }
    New-NvOverlayUsageSelectCase 'a read that throws, not tried again till the file moves' $on @(
        [ordered]@{ now = $now; files = @($bad) },
        [ordered]@{ now = '2026-10-20T03:00:31Z' },
        [ordered]@{ now = '2026-10-20T03:01:02Z'; files = @($cache55) })

    # --- a zone that moves -------------------------------------------------------
    # 01:30 PDT fetched, 01:20 PST now: an age below nothing, the session's
    # reset 01:50 PDT still ahead on the wall clock though passed, the week's
    # 01:10 PST behind
    New-NvOverlayUsageSelectCase 'Pacific, across the fall-back' $on @([ordered]@{ now = '2026-11-01T09:20:00Z'; files = @(
                [ordered]@{ path = $cachePath; text = (Get-NvOverlayUsageCache ([ordered]@{ utilization = [ordered]@{ limits = @(
                                    [ordered]@{ kind = 'session'; percent = 20; resets_at = '2026-11-01T08:50:00Z' },
                                    [ordered]@{ kind = 'weekly_all'; percent = 30; resets_at = '2026-11-01T09:10:00Z' }) }; fetchedAtMs = 1793521800000 })); mtime = '2026-11-01T08:30:00Z' },
                (& $rollout $rollA '2026-11-01T08:40:00.000Z' 5 '2026-11-01T08:40:00Z')) }) ([ordered]@{
            zone = 'Pacific Standard Time'; change = [ordered]@{ at = '2026-11-01T09:00:00Z'; before = -420; after = -480 }
        })
} -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    $passes = @($In.passes)
    Use-NvCulture 'en-US' {
        Use-NvTimeZone ([string]$In.zone) {
            Use-NvClock ([string]$passes[0].now) {
                $ctx = New-ChatOverlayContext -ClaudeHome (Join-Path $data 'claude') -CodexHome (Join-Path $data 'codex')
                $ctx.NoFetch = $true
                $ctx.Config = [pscustomobject]@{ liveUsage = [bool]$In.config.liveUsage; codexUsage = [bool]$In.config.codexUsage; copilotUsage = [bool]$In.config.copilotUsage; antigravityUsage = [bool]$In.config.antigravityUsage; usageSeconds = 300 }
                $blocks = @{}
                if ($In.PSObject.Properties['blocks']) {
                    foreach ($b in $In.blocks.PSObject.Properties) {
                        $blocks[$b.Name] = [pscustomobject]@{ Until = $(if ($b.Value.until) { ConvertFrom-NvOverlayUsageUtc ([string]$b.Value.until) } else { $null }); Type = [string]$b.Value.type; Source = 'x' }
                    }
                }
                $out = New-Object System.Collections.Generic.List[object]
                foreach ($p in $passes) {
                    Set-NvClock ([string]$p.now)
                    $now = Get-Date
                    if ($p.PSObject.Properties['files']) { Write-NvOverlayUsageFiles $p.files $data }
                    if ($p.PSObject.Properties['set']) { Set-NvOverlayUsageCtx $ctx $p.set $now }
                    $usage = @()
                    $threw = $false
                    try { $usage = @(Update-ChatOverlayUsage $ctx $false -Blocks $blocks) } catch { $threw = $true }
                    # --- from Invoke-ChatOverlayCycle -------------------------
                    $usageText = (@($usage | ForEach-Object {
                                $u = $_
                                "$($u.provider) " + ((@($u.windows) | ForEach-Object { "$($_.label) $($_.percent)%" }) -join " $($script:ChatqDot) ")
                            }) -join "  $($script:ChatqDot)  ")
                    $short = Get-ChatOverlayRefreshNote $ctx.Refresh $ctx.Live $now
                    foreach ($u in $usage) {
                        $u.status = switch ($u.provider) {
                            'Claude' { Get-ChatOverlayUsageStatus $u ([bool]$ctx.Fetch) $short $(if ($ctx.HoldKind) { $ctx.HoldUntil } else { $null }) $now }
                            'Copilot' { Get-ChatOverlayUsageStatus $u ([bool]$ctx.CopilotFetch) $null $null $now }
                            'Codex' { Get-ChatOverlayUsageStatus $u ([bool]$ctx.CodexFetch) $null $(if ($ctx.CodexWhy) { $ctx.CodexHoldUntil } else { $null }) $now }
                            'Antigravity' { Get-ChatOverlayUsageStatus $u ([bool]$ctx.AgyFetch) $null $(if ($ctx.AgyWhy) { $ctx.AgyHoldUntil } else { $null }) $now }
                            default { Get-ChatOverlayUsageStatus $u $false $null $null $now }
                        }
                    }
                    $out.Add([ordered]@{ usage = @($usage); usageText = $usageText; usageWhy = $(if ($ctx.Config.liveUsage) { $ctx.LiveWhy } else { $null }); error = $threw })
                }
                return , $out.ToArray()
            }
        }
    }
}
