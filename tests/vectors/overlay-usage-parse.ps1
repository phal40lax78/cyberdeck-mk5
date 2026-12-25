# tests/vectors/overlay-usage-parse.ps1: native/vectors/overlay-usage-parse.json (native/SPEC.md 6.1).
# Usage's parsers (native/overlay/collect/src/usage.rs): ConvertFrom-ChatqUtilization
# and ConvertTo-ChatOverlayUsage over the windows it makes (src/overlay-data.ps1),
# ConvertFrom-ChatqCodexLimits and ConvertTo-ChatqResetDate (src/queue.ps1).
#
# A value goes through ConvertFrom-Json first, as the tool's readers take
# it: pwsh 7 makes its dates there, 5.1 keeps them strings. Korea Standard
# Time, now 2026-10-20T03:00:00Z (12:00 there). Times in answers are UTC
# 'o'; a throw is {error: true}, its message each side's own.

function ConvertTo-NvOverlayUsageParseUtc($D) {
    if ($null -eq $D) { return $null }
    return ([datetime]$D).ToUniversalTime().ToString('o', $script:NvInv)
}

function Read-NvOverlayUsageParseValue($V) {
    # $V as the tool's ConvertFrom-Json reads it
    return ('{"v":' + (ConvertTo-NvJson $V -Compress) + '}' | ConvertFrom-Json).v
}

Register-NvVector -Name 'overlay-usage-parse' -About 'Usage''s parsers (native/overlay/collect/src/usage.rs), golden. util: ConvertFrom-ChatqUtilization of u read by ConvertFrom-Json, its windows {label, percent, resetsAt, severity}, and entry, the windows ConvertTo-ChatOverlayUsage Claude cache makes of them a minute after (label, percent, resetsAt as epoch ms, severity, limited). codex: ConvertFrom-ChatqCodexLimits of r, {label, type, percent, resetsAt}. reset: ConvertTo-ChatqResetDate of v. Korea Standard Time, now 2026-10-20T03:00:00Z; a stamp with no zone is UTC to 5.1 and the zone''s wall clock to pwsh 7. Times are UTC o; a throw is {error: true}.' -Cases {
    $u = { param($n, $v) [ordered]@{ name = "util: $n"; input = [ordered]@{ do = 'util'; u = $v } } }
    $c = { param($n, $v) [ordered]@{ name = "codex: $n"; input = [ordered]@{ do = 'codex'; r = $v } } }
    $r = { param($n, $v) [ordered]@{ name = "reset: $n"; input = [ordered]@{ do = 'reset'; v = $v } } }

    # --- ConvertFrom-ChatqUtilization, and the entry's rounding --------------
    & $u 'labels, a server colour, and banker''s rounding' ([ordered]@{ limits = @(
                [ordered]@{ kind = 'session'; percent = 0.5; resets_at = '2026-10-20T07:00:00Z'; severity = 'normal' },
                [ordered]@{ kind = 'weekly_all'; percent = 1.5; resets_at = '2026-10-24T00:00:00Z' },
                [ordered]@{ kind = 'five_hour'; percent = 99.5 },
                [ordered]@{ kind = 'seven_day'; percent = 99.6 },
                [ordered]@{ kind = 'weekly'; percent = 74.5; severity = $null },
                [ordered]@{ kind = 'SESSION'; percent = 2.5; resets_at = '2026-10-20T02:59:59Z' }
            ) })
    & $u 'a passed reset takes its server colour with it' ([ordered]@{ limits = @(
                [ordered]@{ kind = 'session'; percent = 100; resets_at = '2026-10-20T02:00:00Z'; severity = 'critical' },
                [ordered]@{ kind = 'weekly_all'; percent = 80; resets_at = '2026-10-24T00:00:00Z'; severity = 'warning' }
            ) })
    & $u 'a model''s week once used' ([ordered]@{ limits = @(
                [ordered]@{ kind = 'weekly_scoped'; percent = 3; scope = [ordered]@{ model = [ordered]@{ display_name = 'Opus' } } },
                [ordered]@{ kind = 'weekly_scoped'; percent = 0; scope = [ordered]@{ model = [ordered]@{ display_name = 'Sonnet' } } },
                [ordered]@{ kind = 'weekly_scoped'; percent = 9; scope = [ordered]@{ model = $null } },
                [ordered]@{ kind = 'overage'; percent = 50 }
            ) })
    & $u 'percents as strings, null and missing' ([ordered]@{ limits = @(
                [ordered]@{ kind = 'session'; percent = '42.5' },
                [ordered]@{ kind = 'weekly_all'; percent = $null },
                [ordered]@{ kind = 'five_hour' }
            ) })
    & $u 'a percent that will not cast' ([ordered]@{ limits = @([ordered]@{ kind = 'session'; percent = 'lots' }) })
    & $u 'the older fields' ([ordered]@{
            five_hour = [ordered]@{ utilization = 30; resets_at = '2026-10-20T05:59:59.855Z' }
            seven_day = [ordered]@{ utilization = $null; resets_at = '2026-10-24T00:00:00Z' }
        })
    & $u 'an empty list falls back, a list of nothing does not' ([ordered]@{ limits = @(); five_hour = [ordered]@{ utilization = 5 } })
    & $u 'items that are nothing' ([ordered]@{ limits = @($null, 0, ''); five_hour = [ordered]@{ utilization = 5 } })

    # --- ConvertFrom-ChatqCodexLimits ------------------------------------------
    & $c 'snake case' ([ordered]@{
            primary = [ordered]@{ used_percent = 12.5; window_minutes = 300; resets_at = 1792476000 }
            secondary = [ordered]@{ used_percent = 40; window_minutes = 10080; resets_at = 1792800000 }
        })
    & $c 'camel case, a month' ([ordered]@{ primary = [ordered]@{ usedPercent = 3; windowDurationMins = 43200; resetsAt = 1794000000 } })
    & $c 'no length: by place' ([ordered]@{ primary = [ordered]@{ used_percent = 1 }; secondary = [ordered]@{ used_percent = 2 } })
    & $c 'lengths at the edges' ([ordered]@{
            primary = [ordered]@{ used_percent = 5; window_minutes = 300.5 }
            secondary = [ordered]@{ used_percent = 6; window_minutes = 10081 }
        })
    & $c 'no used percent, no window, resets of nothing' ([ordered]@{
            primary = [ordered]@{ window_minutes = 300 }
            secondary = [ordered]@{ used_percent = '7'; resets_at = 0 }
        })
    & $c 'a reset past the calendar' ([ordered]@{ primary = [ordered]@{ used_percent = 8; resets_at = 999999999999999 }; secondary = $null })
    & $c 'a length that will not cast' ([ordered]@{ primary = [ordered]@{ used_percent = 5; window_minutes = 'long' } })

    # --- ConvertTo-ChatqResetDate -----------------------------------------------
    & $r ':29.5 down' '2026-10-20T04:59:29.500Z'
    & $r ':29.9999999 down' '2026-10-20T04:59:29.9999999Z'
    & $r ':30 up' '2026-10-20T04:59:30Z'
    & $r ':30.5 up' '2026-10-20T04:59:30.500Z'
    & $r 'an offset' '2026-10-20T13:59:45+09:00'
    & $r 'no zone' '2026-10-20T13:59:45'
    & $r 'not a date' 'soon'
    & $r 'a number' 1792476000
} -Expect {
    param($In, $Name)
    Use-NvCulture 'en-US' {
        Use-NvTimeZone 'Korea Standard Time' {
            Use-NvClock '2026-10-20T03:00:00Z' {
                switch ([string]$In.do) {
                    'util' {
                        $v = Read-NvOverlayUsageParseValue $In.u
                        try {
                            $w = @(ConvertFrom-ChatqUtilization $v)
                            $now = Get-Date
                            $e = ConvertTo-ChatOverlayUsage 'Claude' 'cache' ([pscustomobject]@{ Windows = $w; At = $now.AddMinutes(-1) }) $now '' @{}
                        }
                        catch { return [ordered]@{ error = $true } }
                        return [ordered]@{
                            windows = @($w | ForEach-Object {
                                    [ordered]@{ label = $_.Label; percent = $_.Percent; resetsAt = (ConvertTo-NvOverlayUsageParseUtc $_.ResetsAt); severity = $_.Severity }
                                })
                            entry = @($e.windows | ForEach-Object {
                                    [ordered]@{ label = $_.label; percent = $_.percent; resetsAt = $_.resetsAt; severity = $_.severity; limited = $_.limited }
                                })
                        }
                    }
                    'codex' {
                        $v = Read-NvOverlayUsageParseValue $In.r
                        try { $w = @(ConvertFrom-ChatqCodexLimits $v) } catch { return [ordered]@{ error = $true } }
                        return , @($w | ForEach-Object {
                                [ordered]@{ label = $_.Label; type = $_.Type; percent = $_.Percent; resetsAt = (ConvertTo-NvOverlayUsageParseUtc $_.ResetsAt) }
                            })
                    }
                    'reset' {
                        return (ConvertTo-NvOverlayUsageParseUtc (ConvertTo-ChatqResetDate (Read-NvOverlayUsageParseValue $In.v)))
                    }
                }
                throw "no such do: $($In.do)"
            }
        }
    }
}
