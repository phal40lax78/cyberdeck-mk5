# tests/vectors/overlay-ask-phone.ps1: the reset ask's phone alert, as the
# Rust host does it itself (native/overlay/collect/src/phonesteps.rs,
# ask_phone). The generator for native/vectors/overlay-ask-phone.json; the
# runner is native/overlay/collect/tests/ask_phone.rs.
#
# Every case is the whole step, Invoke-ChatOverlayActStep ask-phone, over a
# data/ of its own: `config` config.json's text, `ask` and `keys` as the
# host's job sends them (Ask::to_step_json), `idle` the seconds since the
# last input, `block` a file put where data/outbox would be. The clock is
# pinned and the zone UTC.
#
# An answer is the step's done and said, the outbox's files, how many senders
# were started and the overlay log lines. The .NET text of a failure is cut
# from its line (<why>): the host words it its own way.

$script:NvOapNow = '2026-10-15T05:00:00.000Z'

function Get-NvOapAsk([int]$Count = 1, [int]$Restart = 0, $ResetsAt = '2026-10-15T04:00:00.000Z', [string]$Cause = '') {
    [ordered]@{ count = $Count; resetsAt = $ResetsAt; items = @(); keys = @('k1'); restart = $Restart; cause = $Cause; left = 0 }
}

function New-NvOapCase([string]$Name, $Fields) {
    $i = [ordered]@{ config = '{"ntfy":{"topic":"t"}}'; ask = (Get-NvOapAsk); keys = @('k1'); idle = 600; block = $false }
    # not $Fields.Keys: a field here is named keys
    foreach ($f in $Fields.GetEnumerator()) { $i[$f.Key] = $f.Value }
    [ordered]@{ name = $Name; input = $i }
}

Register-NvVector -Name 'overlay-ask-phone' -About 'Invoke-ChatOverlayActStep ask-phone (src/overlay-host.ps1): Send-ChatqResetAskAlert (src/phone.ps1) over a data folder of the case''s own, the clock 2026-10-15T05:00Z and the zone UTC. outbox: the files written; starts: senders started; log: overlay log lines' -Cases {
    New-NvOapCase 'sent, the reset past' @{}
    New-NvOapCase 'the reset ahead today' @{ ask = (Get-NvOapAsk -ResetsAt '2026-10-15T07:30:00.000Z') }
    New-NvOapCase 'the reset tomorrow' @{ ask = (Get-NvOapAsk -ResetsAt '2026-10-16T07:00:00.000Z') }
    New-NvOapCase 'no reset time' @{ ask = (Get-NvOapAsk -ResetsAt $null) }
    New-NvOapCase 'all cut off by a restart' @{ ask = (Get-NvOapAsk -Count 2 -Restart 2 -Cause 'oom') }
    New-NvOapCase 'some cut off by a restart' @{ ask = (Get-NvOapAsk -Count 3 -Restart 1 -Cause 'crash') }
    New-NvOapCase 'three chats' @{ ask = (Get-NvOapAsk -Count 3) }
    New-NvOapCase 'at the PC' @{ idle = 10 }
    New-NvOapCase 'at the PC, phoneWhilePresent' @{ idle = 10; config = '{"ntfy":{"topic":"t"},"phoneWhilePresent":true}' }
    New-NvOapCase 'quietMinutes 1' @{ idle = 61; config = '{"ntfy":{"topic":"t"},"quietMinutes":1}' }
    New-NvOapCase 'quietMinutes 0 is never away' @{ idle = 9999; config = '{"ntfy":{"topic":"t"},"quietMinutes":0}' }
    New-NvOapCase 'no ask' @{ ask = $null }
    New-NvOapCase 'no keys' @{ keys = @() }
    New-NvOapCase 'no channel' @{ config = '{}' }
    New-NvOapCase 'live alerts off' @{ config = '{"ntfy":{"topic":"t"},"liveAlerts":false}' }
    New-NvOapCase 'limited not let through' @{ config = '{"ntfy":{"topic":"t"},"phoneEvents":["done"]}' }
    New-NvOapCase 'limited let through' @{ config = '{"ntfy":{"topic":"t"},"phoneEvents":["limited"]}' }
    New-NvOapCase 'the outbox cannot be made' @{ block = $true }
} -Expect {
    param($In, $Name)
    $dir = Enter-NvData $Name
    $u8 = $script:NvUtf8
    [IO.File]::WriteAllBytes((Join-Path $dir 'config.json'), $u8.GetBytes([string]$In.config))
    if ($In.block) { [IO.File]::WriteAllBytes((Join-Path $dir 'outbox'), [byte[]]@()) }
    $script:NvOapLog = [System.Collections.Generic.List[object]]::new()
    $script:NvOapStarts = 0
    function Write-ChatOverlayLog {
        param([string]$Text, [switch]$Always)
        if ($Text -match '^(phone: reset alert: )') { $Text = $Matches[1] + '<why>' }
        [void]$script:NvOapLog.Add([ordered]@{ text = $Text; always = [bool]$Always })
    }
    function Start-ChatqOutboxSender { $script:NvOapStarts++; return $true }
    $seam = $script:ChatqIdleSeam
    try {
        $script:ChatqIdleSeam = [double]$In.idle
        Use-NvTimeZone 'UTC' {
            Use-NvClock $script:NvOapNow {
                $a = [pscustomobject]@{ keys = @($In.keys); phone = $true; ask = $In.ask; claudeHome = (Join-Path $HOME '.claude') }
                $r = Invoke-ChatOverlayActStep 'ask-phone' $a
                $script:NvOapDone = [bool]$r.done
                $script:NvOapSaid = [string]$r.request.said
            }
        }
    }
    finally { $script:ChatqIdleSeam = $seam }
    $od = Join-Path $dir 'outbox'
    $rows = @(if (Test-Path -LiteralPath $od -PathType Container) {
            foreach ($f in @(Get-ChildItem -LiteralPath $od -File)) {
                Read-NvJson ([IO.File]::ReadAllText($f.FullName, $u8))
            }
        })
    [ordered]@{ done = $script:NvOapDone; said = $script:NvOapSaid; outbox = @($rows); starts = $script:NvOapStarts; log = @($script:NvOapLog) }
}
