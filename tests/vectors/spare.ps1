# tests/vectors/spare.ps1: native/vectors/spare.json (native/SPEC.md 6.1).
# Jobs for spare quota (chatq -WhenSpare, src/queue.ps1): Get-ChatqSpareHold -
# whether a job waits for the last minutes of the Claude 5 h window, until
# when and of what kind, from the overlay's header.usage, the reserve as
# Get-ChatqReserve gives it, the job (provider, home, whenSpare) and the
# clock; or null when it may run now. kind: no-figure, no-window, full or
# starts; soft is a look and no more (no-figure, no-window), which holds the
# machine awake for nothing. The figure is the reserve's (reserve.ps1's
# entries): fresh, the job's provider and home. Get-NvDueStamp is due.ps1's.

function New-NvSpareCase {
    param([string]$Name, [System.Collections.IDictionary]$More)
    $in = [ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; reserve = [ordered]@{}; job = [ordered]@{ provider = 'claude'; whenSpare = 30 } }
    foreach ($k in $More.Keys) { $in[$k] = $More[$k] }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvSpareJob {
    param($WhenSpare = 30, [string]$Provider = 'claude', [string]$HomeDir)
    $j = [ordered]@{ provider = $Provider }
    if ($HomeDir) { $j['home'] = $HomeDir }
    if ($null -ne $WhenSpare) { $j['whenSpare'] = $WhenSpare }
    return $j
}

function New-NvSpareFive {
    # a fresh Claude figure with one 5h window at $Pct, resetting at $Reset (UTC)
    param($Pct, [string]$Reset = '2026-10-15T09:20:00Z')
    return (New-NvReserveEntry @(, @('5h', $Pct, $Reset)))
}

Register-NvVector -Name 'spare' -About 'Jobs for spare quota (src/queue.ps1): Get-ChatqSpareHold - whether a Claude job with whenSpare minutes (a whole number, 5 to 120) waits for the last minutes of the 5h window, until when and of what kind, from the overlay''s header.usage, the reserve and the clock. No fresh figure (none, stale, over 30 minutes old, another provider''s or home''s) or no 5h window with a reset ahead: a soft look again in 5 minutes; a window at or past 100 minus the reserve''s 5h share: its reset and a minute; before the last minutes: their start; inside them with quota left: none.' -Cases {
    New-NvSpareCase 'before the last 30 minutes' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T10:00:00Z') })
    New-NvSpareCase 'a minute before they begin' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T09:31:00Z') })
    New-NvSpareCase 'the minute they begin' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T09:30:00Z') })
    New-NvSpareCase 'inside them' ([ordered]@{ usage = @(New-NvSpareFive 40) })
    New-NvSpareCase 'a second before the reset' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T09:00:01Z') })
    New-NvSpareCase 'a 120 minute window' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T11:00:00Z'); job = (New-NvSpareJob 120) })
    New-NvSpareCase 'a 120 minute window, a minute early' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T11:01:00Z'); job = (New-NvSpareJob 120) })
    New-NvSpareCase 'a 5 minute window, inside it' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T09:05:00Z'); job = (New-NvSpareJob 5) })
    New-NvSpareCase 'a 5 minute window, before it' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T09:06:00Z'); job = (New-NvSpareJob 5) })
    New-NvSpareCase 'a full window' ([ordered]@{ usage = @(New-NvSpareFive 100) })
    New-NvSpareCase 'a window at 99' ([ordered]@{ usage = @(New-NvSpareFive 99) })
    New-NvSpareCase 'a full window long before the last minutes' ([ordered]@{ usage = @(New-NvSpareFive 100 '2026-10-15T13:00:00Z') })
    New-NvSpareCase 'the reserve: the line itself' ([ordered]@{ usage = @(New-NvSpareFive 80); reserve = [ordered]@{ '5h' = 20; week = 15 } })
    New-NvSpareCase 'the reserve: a percent under the line' ([ordered]@{ usage = @(New-NvSpareFive 79); reserve = [ordered]@{ '5h' = 20; week = 15 } })
    New-NvSpareCase 'a week reserve is none of the 5 h window''s' ([ordered]@{ usage = @(New-NvSpareFive 99); reserve = [ordered]@{ week = 20 } })
    New-NvSpareCase 'the 5h label in capitals' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5H', 40, '2026-10-15T10:00:00Z'))) })
    New-NvSpareCase 'the 5 h window after the week' ([ordered]@{ usage = @(New-NvReserveEntry @(@('week', 90, '2026-10-18T09:00:00Z'), @('5h', 40, '2026-10-15T10:00:00Z'))) })
    New-NvSpareCase 'the provider in other letters' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T10:00:00Z'); job = (New-NvSpareJob 30 'CLAUDE') })
    New-NvSpareCase 'no usage at all' ([ordered]@{ usage = @() })
    New-NvSpareCase 'a stale figure' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 40, '2026-10-15T10:00:00Z')) -Stale $true) })
    New-NvSpareCase 'a figure 29 minutes old' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 40, '2026-10-15T10:00:00Z')) -AgoMin 29) })
    New-NvSpareCase 'a figure 31 minutes old' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 40, '2026-10-15T10:00:00Z')) -AgoMin 31) })
    New-NvSpareCase 'another provider''s figure' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 40, '2026-10-15T10:00:00Z')) -Provider 'Codex') })
    New-NvSpareCase 'a job with a home, the figure naming none' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T10:00:00Z'); job = (New-NvSpareJob 30 'claude' 'work') })
    New-NvSpareCase 'a job with a home, the figure asked under it' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 40, '2026-10-15T10:00:00Z')) -HomeDir 'work'); job = (New-NvSpareJob 30 'claude' 'work') })
    New-NvSpareCase 'a home written another way' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 40, '2026-10-15T10:00:00Z')) -HomeDir 'Work/'); job = (New-NvSpareJob 30 'claude' 'work') })
    New-NvSpareCase 'a job with no home, the figure naming one' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 40, '2026-10-15T10:00:00Z')) -HomeDir 'work') })
    New-NvSpareCase 'a window reset a second ago' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T08:59:59Z') })
    New-NvSpareCase 'a window resetting this moment' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T09:00:00Z') })
    New-NvSpareCase 'no reset known' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 40, $null))) })
    New-NvSpareCase 'no 5h window at all' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('week', 40, '2026-10-18T09:00:00Z'))) })
    New-NvSpareCase 'a full window already reset' ([ordered]@{ usage = @(New-NvSpareFive 100 '2026-10-15T08:00:00Z') })
    New-NvSpareCase 'a codex job' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T10:00:00Z'); job = (New-NvSpareJob 30 'codex') })
    New-NvSpareCase 'a job with no whenSpare' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T10:00:00Z'); job = (New-NvSpareJob $null) })
    New-NvSpareCase 'whenSpare 4 is not a spare job' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T10:00:00Z'); job = (New-NvSpareJob 4) })
    New-NvSpareCase 'whenSpare 121 is not a spare job' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T10:00:00Z'); job = (New-NvSpareJob 121) })
    New-NvSpareCase 'a fractional whenSpare is not a spare job' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T10:00:00Z'); job = (New-NvSpareJob 30.5) })
    New-NvSpareCase 'a text whenSpare is not a spare job' ([ordered]@{ usage = @(New-NvSpareFive 40 '2026-10-15T10:00:00Z'); job = (New-NvSpareJob '30') })
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    Use-NvTimeZone 'UTC' {
        Use-NvClock ([string]$In.now) {
            $rsv = @{}
            foreach ($p in $In.reserve.PSObject.Properties) { $rsv[$p.Name] = [int]$p.Value }
            $h = Get-ChatqSpareHold -Usage @($In.usage) -Reserve $(if ($rsv.Count) { $rsv } else { $null }) -Job $In.job -Now (Get-Date)
            return [ordered]@{ hold = $(if ($h) { [ordered]@{ until = (Get-NvDueStamp $h.Until); kind = [string]$h.Kind; soft = [bool]$h.Soft } } else { $null }) }
        }
    }
}
