# tests/vectors/overlay-lookcadence.ps1: native/vectors/overlay-lookcadence.json,
# the cut-off look's cadence as Invoke-ChatOverlayCycle keeps it
# (Test-ChatOverlayLookDue), as the Rust pass keeps it for the look's scan
# worker (native/overlay/collect/src/host/look.rs, Cadence). A case is a run
# of passes, each {t, sig, on, hold, pending}: t seconds on from the
# start, sig the pass's CutSig, on whether anything the look serves is on,
# hold a -Peek pass while the crash continue is on, and pending a look
# that found a window still waiting on VS Code's log, so CutAgain is set
# 2 s on as the cycle sets it. The answer: off, wait or look, pass by pass.

function Invoke-NvLookCadence($In) {
    $base = [datetime]::new(2026, 10, 28, 9, 0, 0, [DateTimeKind]::Utc)
    $ctx = @{ CutSig = $null; CutAt = [datetime]::MinValue; CutAgain = $null }
    return @(foreach ($p in @($In.passes)) {
            $now = $base.AddSeconds([double]$p.t)
            $due = Test-ChatOverlayLookDue $ctx ([string]$p.sig) ([bool]$p.on) $now -Hold:([bool]$p.hold)
            if ($due -eq 'look' -and $p.pending) { $ctx.CutAgain = $now.AddSeconds(2) }
            $due
        })
}

Register-NvVector -Name 'overlay-lookcadence' -About "the cut-off look's cadence (Test-ChatOverlayLookDue): due at the first pass, a minute after the last, at once when CutSig changes (compared without case), 2 s on where a window waits on VS Code's log (CutAgain), never on a held -Peek pass, and off - its scans emptied - while nothing it serves is on" -Cases {
    $P = { param($t, $sig = 'a=idle|q', $on = $true, $hold = $false, $pending = $false) [ordered]@{ t = $t; sig = $sig; on = $on; hold = $hold; pending = $pending } }
    $C = { param($name, $passes) [ordered]@{ name = $name; input = [ordered]@{ passes = @($passes) } } }
    & $C 'the first pass looks, then a minute apart' @((& $P 0), (& $P 2), (& $P 59.9), (& $P 60), (& $P 61), (& $P 120))
    & $C 'the minute counts from the look, not the first' @((& $P 0), (& $P 30), (& $P 59), (& $P 60.5), (& $P 119), (& $P 120.5))
    & $C 'a new sig looks at once' @((& $P 0), (& $P 2 'a=busy|q'), (& $P 4 'a=busy|q'), (& $P 6 'a=busy|q2'), (& $P 8 'a=busy|q2'))
    & $C 'a sig in another case is the same' @((& $P 0 'A=Idle|Q'), (& $P 2 'a=idle|q'), (& $P 4 'a=IDLE|q'))
    & $C 'a sig back to the one before is a change' @((& $P 0 'x'), (& $P 2 'y'), (& $P 4 'x'))
    & $C 'an empty sig at the start' @((& $P 0 ''), (& $P 2 ''), (& $P 4 'a'))
    & $C 'off drops nothing of the minute' @((& $P 0), (& $P 10 'a=idle|q' $false), (& $P 20), (& $P 60))
    & $C 'off then a new sig: due on' @((& $P 0), (& $P 10 'b' $false), (& $P 20 'b'), (& $P 22 'b'))
    & $C 'off from the start' @((& $P 0 'a' $false), (& $P 2 'a' $false), (& $P 4 'a'))
    & $C 'a held pass waits, the next looks' @((& $P 0), (& $P 61 'a=idle|q' $true $true), (& $P 63))
    & $C 'held from the start' @((& $P 0 'a' $true $true), (& $P 2 'a' $true $false))
    & $C 'a new sig while held waits for the hold' @((& $P 0), (& $P 2 'b' $true $true), (& $P 4 'b'))
    & $C 'a window pending: again 2 s on' @((& $P 0 'a' $true $false $true), (& $P 1 'a'), (& $P 2 'a'), (& $P 3 'a'), (& $P 60 'a'), (& $P 62 'a'))
    & $C 'pending again and again' @((& $P 0 'a' $true $false $true), (& $P 2 'a' $true $false $true), (& $P 4 'a'), (& $P 6 'a'))
    & $C 'a pending look then a new sig' @((& $P 0 'a' $true $false $true), (& $P 1 'b'), (& $P 3 'b'), (& $P 4 'b'))
    & $C 'CutAgain kept through off' @((& $P 0 'a' $true $false $true), (& $P 1 'a' $false), (& $P 2.5 'a'))
    & $C 'CutAgain kept through a hold' @((& $P 0 'a' $true $false $true), (& $P 2 'a' $true $true), (& $P 3 'a'))
} -Expect {
    param($In, $Name)
    return ,@(Invoke-NvLookCadence $In)
}
