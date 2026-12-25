# tests/vectors/reserve.ps1: native/vectors/reserve.json (native/SPEC.md 6.1).
# The usage reserve (src/queue.ps1): part of the 5 h and weekly windows kept
# free for the user's own work, a queued job waiting while a window is that
# much used.
#   hold    Get-ChatqReserveHold: header.usage[] of data/overlay.json, the
#           reserve as Get-ChatqReserve gives it, a job's provider and home,
#           the clock -> the time the job waits until and the words for it, or
#           null. Until is a window's reset and a minute (the 60 s a limit
#           waits after its reset too), UTC; a window whose reset + 60 s is
#           at or before the clock holds nothing, so the minute after a
#           reset still holds. Get-ChatqDueTime takes it as
#           $W.reserve, Get-ChatqEta for its words (due.json, board.json).
#   config  Get-ChatqReserve: data/config.json -> the reserve it holds, or null.
#   agy-block  Get-ChatqAgyBlock: header.usage[] and the clock -> the block the
#           overlay's Antigravity figure makes (a full weekly bucket whose reset
#           is ahead: until, type, source, and at, the figure's own time), or
#           null. The hold cases with provider antigravity pin that the reserve
#           covers its week window.
# An entry is the overlay's own: provider, source, at (epoch ms), stale, home,
# windows[{label, percent, resetsAt (epoch ms or null), limited}]. A home is
# compared as Get-ChatqFolderKey does: trimmed, made absolute, no trailing
# separator, case folded.
# Get-NvDueStamp is due.ps1's.

function New-NvReserveCase {
    param([string]$Name, [System.Collections.IDictionary]$More)
    $in = [ordered]@{ fn = 'hold'; now = '2026-10-15T09:00:00.0000000Z' }
    foreach ($k in $More.Keys) { $in[$k] = $More[$k] }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvReserveEntry {
    # an overlay usage entry: $Windows are @(label, percent, resetsAt UTC or $null
    # [, limited: the overlay's own flag, by default percent at 100 or more]);
    # at is $AgoMin before the clock
    param([object[]]$Windows, [double]$AgoMin = 2, [bool]$Stale = $false, [string]$Provider = 'Claude', [string]$HomeDir)
    $ms = { param($s) [DateTimeOffset]::Parse($s, [System.Globalization.CultureInfo]::InvariantCulture).ToUnixTimeMilliseconds() }
    $e = [ordered]@{ provider = $Provider; source = 'live'; at = [int64]((& $ms '2026-10-15T09:00:00Z') - 60000 * $AgoMin); stale = $Stale }
    if ($HomeDir) { $e['home'] = $HomeDir }
    $e['windows'] = @(foreach ($w in $Windows) {
            [ordered]@{ label = $w[0]; percent = $w[1]; resetsAt = $(if ($w[2]) { & $ms $w[2] } else { $null }); limited = $(if ($w.Count -gt 3) { [bool]$w[3] } else { $w[1] -ge 100 }) }
        })
    return $e
}

Register-NvVector -Name 'reserve' -About 'The usage reserve (src/queue.ps1): Get-ChatqReserveHold - whether a job of a provider (and a home) waits, until when and with what words, from the overlay''s header.usage and config.json''s usage.reserve - and Get-ChatqReserve, the reserve config.json holds; Get-ChatqAgyBlock, the block of the Antigravity figure. A window holds at or past 100 minus its reserve, until its reset and a minute; only 5h and week; none on a stale figure, one over 30 minutes old, another provider''s, another home''s, or a reset that is not ahead.' -Cases {
    $r = [ordered]@{ '5h' = 20; week = 15 }
    $five = New-NvReserveEntry @(, @('5h', 85, '2026-10-15T11:00:00Z'))
    New-NvReserveCase 'a 5 h window past the line' ([ordered]@{ usage = @($five); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'the provider in other letters' ([ordered]@{ usage = @($five); reserve = $r; provider = 'CLAUDE' })
    New-NvReserveCase 'the line itself' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 80, '2026-10-15T11:00:00Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'one percent under the line' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 79, '2026-10-15T11:00:00Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'a full window' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 100, '2026-10-15T11:00:00Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'the weekly window' ([ordered]@{ usage = @(New-NvReserveEntry @(@('5h', 10, '2026-10-15T11:00:00Z'), @('week', 85, '2026-10-18T09:00:00Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'the weekly line itself' ([ordered]@{ usage = @(New-NvReserveEntry @(@('5h', 10, '2026-10-15T11:00:00Z'), @('week', 85, '2026-10-18T09:00:00Z'))); reserve = [ordered]@{ week = 15 }; provider = 'claude' })
    New-NvReserveCase 'both held: the later reset' ([ordered]@{ usage = @(New-NvReserveEntry @(@('5h', 95, '2026-10-15T11:00:00Z'), @('week', 90, '2026-10-18T09:00:00Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'both held: the 5 h reset the later' ([ordered]@{ usage = @(New-NvReserveEntry @(@('5h', 95, '2026-10-15T14:00:00Z'), @('week', 90, '2026-10-15T12:00:00Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'both held, one reset: the first window' ([ordered]@{ usage = @(New-NvReserveEntry @(@('week', 95, '2026-10-15T12:00:00Z'), @('5h', 95, '2026-10-15T12:00:00Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'a window with no reserve of its own' ([ordered]@{ usage = @(New-NvReserveEntry @(@('5h', 10, '2026-10-15T11:00:00Z'), @('week', 99, '2026-10-18T09:00:00Z'))); reserve = [ordered]@{ '5h' = 20 }; provider = 'claude' })
    New-NvReserveCase 'a model''s own week limit' ([ordered]@{ usage = @(New-NvReserveEntry @(@('5h', 10, '2026-10-15T11:00:00Z'), @('Opus week', 99, '2026-10-18T09:00:00Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'no reserve' ([ordered]@{ usage = @($five); reserve = [ordered]@{}; provider = 'claude' })
    New-NvReserveCase 'a stale figure' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 95, '2026-10-15T11:00:00Z')) -Stale $true); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'a figure 29 minutes old' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 95, '2026-10-15T11:00:00Z')) -AgoMin 29); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'a figure 30 minutes old' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 95, '2026-10-15T11:00:00Z')) -AgoMin 30); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'a figure 31 minutes old' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 95, '2026-10-15T11:00:00Z')) -AgoMin 31); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'no usage at all' ([ordered]@{ usage = @(); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'another provider''s figure' ([ordered]@{ usage = @($five); reserve = $r; provider = 'codex' })
    New-NvReserveCase 'a codex figure for a codex job' ([ordered]@{ usage = @($five, (New-NvReserveEntry @(, @('week', 99, '2026-10-18T09:00:00Z')) -Provider 'Codex')); reserve = $r; provider = 'codex' })
    New-NvReserveCase 'a reset a second ago' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 95, '2026-10-15T08:59:59Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'a reset this moment' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 95, '2026-10-15T09:00:00Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'a reset 30 s ago, over the line: held until reset + 60 s' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 95, '2026-10-15T08:59:30Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'a reset a minute ago: the minute is over' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 95, '2026-10-15T08:59:00Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'a reset a second ahead'([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 95, '2026-10-15T09:00:01Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'no reset known' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 95, $null))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'a window past its reset next to one held' ([ordered]@{ usage = @(New-NvReserveEntry @(@('5h', 95, '2026-10-15T08:00:00Z'), @('week', 95, '2026-10-18T09:00:00Z'))); reserve = $r; provider = 'claude' })
    New-NvReserveCase 'a lane with a home, the figure naming none' ([ordered]@{ usage = @($five); reserve = $r; provider = 'claude'; home = 'work' })
    New-NvReserveCase 'a lane with a home, the figure asked under it' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 85, '2026-10-15T11:00:00Z')) -HomeDir 'work'); reserve = $r; provider = 'claude'; home = 'work' })
    New-NvReserveCase 'a home written another way' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 85, '2026-10-15T11:00:00Z')) -HomeDir 'Work/'); reserve = $r; provider = 'claude'; home = 'work' })
    New-NvReserveCase 'a lane with a home, the figure asked under another' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 85, '2026-10-15T11:00:00Z')) -HomeDir 'ci'); reserve = $r; provider = 'claude'; home = 'work' })
    New-NvReserveCase 'a lane with no home, the figure naming one' ([ordered]@{ usage = @(New-NvReserveEntry @(, @('5h', 85, '2026-10-15T11:00:00Z')) -HomeDir 'work'); reserve = $r; provider = 'claude' })

    # Antigravity: the reserve covers its weekly bucket with no code of its own
    # (the week window; the provider matched case-blind), a 5h reserve does not
    $agy = { param($pct, $reset = '2026-10-18T09:00:00Z', [string]$Label = 'week', [double]$Ago = 2, [bool]$Stale = $false) New-NvReserveEntry @(, @($Label, $pct, $reset)) -Provider 'Antigravity' -AgoMin $Ago -Stale $Stale }
    $wk = [ordered]@{ week = 15 }
    New-NvReserveCase 'antigravity: its weekly bucket past the line' ([ordered]@{ usage = @(& $agy 85); reserve = $wk; provider = 'antigravity' })
    New-NvReserveCase 'antigravity: the provider in capitals' ([ordered]@{ usage = @(& $agy 85); reserve = $wk; provider = 'ANTIGRAVITY' })
    New-NvReserveCase 'antigravity: one percent under the line' ([ordered]@{ usage = @(& $agy 84); reserve = $wk; provider = 'antigravity' })
    New-NvReserveCase 'antigravity: a full weekly bucket, the reserve both windows' ([ordered]@{ usage = @(& $agy 100); reserve = $r; provider = 'antigravity' })
    New-NvReserveCase 'antigravity: a 5h-only reserve holds nothing of the week' ([ordered]@{ usage = @(& $agy 99); reserve = [ordered]@{ '5h' = 20 }; provider = 'antigravity' })
    New-NvReserveCase 'antigravity: a Claude job is not held by it' ([ordered]@{ usage = @(& $agy 99); reserve = $wk; provider = 'claude' })
    New-NvReserveCase 'antigravity: its figure over 30 minutes old' ([ordered]@{ usage = @(& $agy 99 '2026-10-18T09:00:00Z' 'week' 31); reserve = $wk; provider = 'antigravity' })
    New-NvReserveCase 'antigravity: a stale figure' ([ordered]@{ usage = @(& $agy 99 '2026-10-18T09:00:00Z' 'week' 2 $true); reserve = $wk; provider = 'antigravity' })
    New-NvReserveCase 'antigravity: a reset a minute ago, the minute over' ([ordered]@{ usage = @(& $agy 99 '2026-10-15T08:59:00Z'); reserve = $wk; provider = 'antigravity' })

    # Get-ChatqAgyBlock: the overlay's Antigravity figure, a full weekly bucket whose reset is ahead
    $abCase = { param($name, $usage) New-NvReserveCase $name ([ordered]@{ fn = 'agy-block'; usage = @($usage) }) }
    & $abCase 'agy-block: a full weekly bucket is a block, weekly, from the usage figure, at the figure''s time' @(& $agy 100)
    & $abCase 'agy-block: more than full' @(& $agy 100.5)
    & $abCase 'agy-block: 99.9% is no block' @(& $agy 99.9)
    # the overlay writes percent as a whole number, so 0.3% left reads 100 with limited false
    & $abCase 'agy-block: 0.3% left, percent rounded to 100, limited false: no block' @(New-NvReserveEntry @(, @('week', 100, '2026-10-18T09:00:00Z', $false)) -Provider 'Antigravity')
    & $abCase 'agy-block: 0% left, percent 100, limited true: a block' @(New-NvReserveEntry @(, @('week', 100, '2026-10-18T09:00:00Z', $true)) -Provider 'Antigravity')
    & $abCase 'agy-block: limited true on a window under 100% is a block' @(New-NvReserveEntry @(, @('week', 60, '2026-10-18T09:00:00Z', $true)) -Provider 'Antigravity')
    & $abCase 'agy-block: the label in other letters' @(& $agy 100 '2026-10-18T09:00:00Z' 'Week')
    & $abCase 'agy-block: a 5h window is not the week' @(& $agy 100 '2026-10-15T11:00:00Z' '5h')
    & $abCase 'agy-block: a model''s own week is not the week' @(& $agy 100 '2026-10-18T09:00:00Z' 'Opus week')
    & $abCase 'agy-block: a reset a second ahead' @(& $agy 100 '2026-10-15T09:00:01Z')
    & $abCase 'agy-block: a reset this moment is no block' @(& $agy 100 '2026-10-15T09:00:00Z')
    & $abCase 'agy-block: a reset a second ago' @(& $agy 100 '2026-10-15T08:59:59Z')
    & $abCase 'agy-block: no reset known' @(& $agy 100 $null)
    & $abCase 'agy-block: a stale figure' @(& $agy 100 '2026-10-18T09:00:00Z' 'week' 2 $true)
    & $abCase 'agy-block: a figure 29 minutes old' @(& $agy 100 '2026-10-18T09:00:00Z' 'week' 29)
    & $abCase 'agy-block: a figure 30 minutes old' @(& $agy 100 '2026-10-18T09:00:00Z' 'week' 30)
    & $abCase 'agy-block: a figure 31 minutes old' @(& $agy 100 '2026-10-18T09:00:00Z' 'week' 31)
    & $abCase 'agy-block: no usage at all' @()
    & $abCase 'agy-block: only another provider''s figure' @($five, (New-NvReserveEntry @(, @('week', 100, '2026-10-18T09:00:00Z')) -Provider 'Codex'))
    & $abCase 'agy-block: the provider in capitals' @(New-NvReserveEntry @(, @('week', 100, '2026-10-18T09:00:00Z')) -Provider 'ANTIGRAVITY')
    & $abCase 'agy-block: a figure that names a home is still the lane''s' @(New-NvReserveEntry @(, @('week', 100, '2026-10-18T09:00:00Z')) -Provider 'Antigravity' -HomeDir 'work')
    & $abCase 'agy-block: of two full weeks the later reset' @(New-NvReserveEntry @(@('week', 100, '2026-10-16T09:00:00Z'), @('week', 100, '2026-10-18T09:00:00Z'), @('week', 40, '2026-10-25T09:00:00Z')) -Provider 'Antigravity')
    & $abCase 'agy-block: a full 5h window beside a weekly one that is not' @(New-NvReserveEntry @(@('5h', 100, '2026-10-15T11:00:00Z'), @('week', 50, '2026-10-18T09:00:00Z')) -Provider 'Antigravity')

    New-NvReserveCase 'config: both' ([ordered]@{ fn = 'config'; config = [ordered]@{ usage = [ordered]@{ reserve = [ordered]@{ '5h' = 20; week = 15 } } } })
    New-NvReserveCase 'config: one window' ([ordered]@{ fn = 'config'; config = [ordered]@{ usage = [ordered]@{ reserve = [ordered]@{ week = 99 } } } })
    New-NvReserveCase 'config: the edges, 1 and 99' ([ordered]@{ fn = 'config'; config = [ordered]@{ usage = [ordered]@{ reserve = [ordered]@{ '5h' = 1; week = 99 } } } })
    New-NvReserveCase 'config: 0 and 100 are no reserve' ([ordered]@{ fn = 'config'; config = [ordered]@{ usage = [ordered]@{ reserve = [ordered]@{ '5h' = 0; week = 100 } } } })
    New-NvReserveCase 'config: a number as text, a fraction' ([ordered]@{ fn = 'config'; config = [ordered]@{ usage = [ordered]@{ reserve = [ordered]@{ '5h' = '20'; week = 15.5 } } } })
    New-NvReserveCase 'config: one bad, one good' ([ordered]@{ fn = 'config'; config = [ordered]@{ usage = [ordered]@{ reserve = [ordered]@{ '5h' = $true; week = 15 } } } })
    New-NvReserveCase 'config: a model''s window is not one' ([ordered]@{ fn = 'config'; config = [ordered]@{ usage = [ordered]@{ reserve = [ordered]@{ 'Opus week' = 20 } } } })
    New-NvReserveCase 'config: an empty reserve' ([ordered]@{ fn = 'config'; config = [ordered]@{ usage = [ordered]@{ reserve = [ordered]@{} } } })
    New-NvReserveCase 'config: a reserve that is not an object' ([ordered]@{ fn = 'config'; config = [ordered]@{ usage = [ordered]@{ reserve = 20 } } })
    New-NvReserveCase 'config: no usage' ([ordered]@{ fn = 'config'; config = [ordered]@{ autoContinue = 'on' } })
    New-NvReserveCase 'config: no file' ([ordered]@{ fn = 'config' })
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    Use-NvTimeZone 'UTC' {
        Use-NvClock ([string]$In.now) {
            if ($In.fn -eq 'config') {
                if ($In.PSObject.Properties['config']) {
                    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $script:ChatqConfigPath) -Force
                    [System.IO.File]::WriteAllText($script:ChatqConfigPath, (ConvertTo-NvJson $In.config), (New-Object System.Text.UTF8Encoding $false))
                }
                $rsv = Get-ChatqReserve
                $out = [ordered]@{}
                if ($rsv) { foreach ($k in '5h', 'week') { if ($rsv.ContainsKey($k)) { $out[$k] = $rsv[$k] } } }
                return [ordered]@{ reserve = $(if ($rsv) { $out } else { $null }) }
            }
            if ($In.fn -eq 'agy-block') {
                $b = Get-ChatqAgyBlock -Usage @($In.usage) -Now (Get-Date)
                return [ordered]@{ block = $(if ($b) { [ordered]@{ until = (Get-NvDueStamp $b.Until); type = $b.Type; source = $b.Source; at = (Get-NvDueStamp $b.At) } } else { $null }) }
            }
            $rsv = @{}
            foreach ($p in $In.reserve.PSObject.Properties) { $rsv[$p.Name] = [int]$p.Value }
            $h = Get-ChatqReserveHold -Usage @($In.usage) -Reserve $(if ($rsv.Count) { $rsv } else { $null }) -Provider ([string]$In.provider) -JobHome $(if ($In.PSObject.Properties['home']) { [string]$In.home } else { '' }) -Now (Get-Date)
            return [ordered]@{ hold = $(if ($h) { [ordered]@{ until = (Get-NvDueStamp $h.Until); why = $h.Why } } else { $null }) }
        }
    }
}
