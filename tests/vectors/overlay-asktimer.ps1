# tests/vectors/overlay-asktimer.ps1: native/vectors/overlay-asktimer.json,
# the reset ask's timer (config overlay.askAutoSeconds) as
# Invoke-ChatOverlayCycle keeps it (Update-ChatOverlayAskTimer), as the
# Rust host keeps it (native/overlay/collect/src/host/look.rs, AskTimer).
# A case is a run of passes, each {t, secs, ask}: t seconds on from the
# start, secs the config's seconds, ask null for none or {keys, restart} as
# the last look found it. The answer: each pass's deadline in seconds from
# the start, null for none.

function Invoke-NvAskTimer($In) {
    $base = [datetime]::new(2026, 10, 28, 9, 0, 0, [DateTimeKind]::Utc)
    $ctx = @{ Ask = $null; AskDue = $null; Config = [pscustomobject]@{ askAutoSeconds = 0 } }
    return @(foreach ($p in @($In.passes)) {
            $now = $base.AddSeconds([double]$p.t)
            $ctx.Config.askAutoSeconds = [int]$p.secs
            $ctx.Ask = if ($p.ask) { [pscustomobject]@{ Keys = @($p.ask.keys | ForEach-Object { [string]$_ }); Restart = [int]$p.ask.restart } } else { $null }
            $at = Update-ChatOverlayAskTimer $ctx $now
            if ($null -eq $at) { $null } else { ($at - $base).TotalSeconds }
        })
}

Register-NvVector -Name 'overlay-asktimer' -About "the reset ask's timer (Update-ChatOverlayAskTimer): its deadline askAutoSeconds after this host first had the ask as it is now, its keys joined and compared with their case; none with no ask, no seconds, or a restart's chat in it, and a wait that ended starts again" -Cases {
    $A = { param([string[]]$keys, $restart = 0) [ordered]@{ keys = @($keys); restart = $restart } }
    $P = { param($t, $secs, $ask) [ordered]@{ t = $t; secs = $secs; ask = $ask } }
    $C = { param($name, $passes) [ordered]@{ name = $name; input = [ordered]@{ passes = @($passes) } } }
    $one = & $A @('a_1')
    $two = & $A @('a_1', 'b_2')
    & $C 'no ask: none' @((& $P 0 30 $null), (& $P 2 30 $null))
    & $C 'no seconds: none' @((& $P 0 0 $one), (& $P 2 0 $one))
    & $C 'negative seconds: none' @((& $P 0 (-5) $one))
    & $C 'the deadline holds from the first pass' @((& $P 0 30 $one), (& $P 2 30 $one), (& $P 29 30 $one), (& $P 31 30 $one))
    & $C 'a chat joining starts the wait again' @((& $P 0 30 $one), (& $P 10 30 $two), (& $P 12 30 $two))
    & $C 'a chat leaving starts it again too' @((& $P 0 30 $two), (& $P 10 30 $one))
    & $C 'the keys in another order are another ask' @((& $P 0 30 $two), (& $P 5 30 (& $A @('b_2', 'a_1'))))
    & $C 'a key in another case is another ask' @((& $P 0 30 $one), (& $P 5 30 (& $A @('A_1'))))
    & $C 'a restart in it: none, and after it the wait starts again' @((& $P 0 30 $one), (& $P 5 30 (& $A @('a_1') 1)), (& $P 8 30 $one))
    & $C 'the ask gone and back starts again' @((& $P 0 30 $one), (& $P 5 30 $null), (& $P 8 30 $one))
    & $C 'the seconds changed keep the deadline' @((& $P 0 30 $one), (& $P 5 60 $one))
    & $C 'seconds off and on start again' @((& $P 0 30 $one), (& $P 5 0 $one), (& $P 8 30 $one))
    & $C 'an ask of no keys' @((& $P 0 30 (& $A @())), (& $P 2 30 (& $A @())), (& $P 4 30 $one))
    & $C 'the most, an hour' @((& $P 0 3600 $one))
} -Expect {
    param($In, $Name)
    return ,@(Invoke-NvAskTimer $In)
}
