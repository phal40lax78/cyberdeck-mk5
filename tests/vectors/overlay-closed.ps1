# tests/vectors/overlay-closed.ps1: native/vectors/overlay-closed.json, the
# close by hand kept in overlay-state.json against a sign-in, as the
# PowerShell overlay keeps and reads it, as the Rust host ports it
# (native/overlay/collect/src/host/close.rs). Kinds:
# - closed: overlay-state.json's text (none for no file) and the sign-in's
#   start (Get-ChatqSignInAt, null where it cannot be told) - whether the
#   overlay was closed by hand in this sign-in (Test-ChatOverlayClosedByHand);
# - mark: the same, and set (Set-ChatOverlayClosed, the file's state) or
#   clear (Clear-ChatOverlayClosed) - whether the close was kept, whether the
#   file was written, and closedSignIn, x and skin as the file then reads;
# - start: a host's start at `now` (Show-ChatOverlayAtStart, the Rust
#   host's close::start_shown) and handoff: a restarting host's stamp at
#   `now` (Set-ChatOverlayHandoff, close::hand_off) - whether the file was
#   written, and hidden, handoff, x and skin as it then reads.
# The file's other keys are not compared: PowerShell writes its own list
# back, the Rust host every key it found.

function Read-NvOverlayClosedBytes {
    $p = $script:ChatOverlayStatePath
    if (-not (Test-Path -LiteralPath $p)) { return $null }
    return [Convert]::ToBase64String([IO.File]::ReadAllBytes($p))
}

function Invoke-NvOverlayClosed($In) {
    if ($null -ne $In.state) { [IO.File]::WriteAllBytes($script:ChatOverlayStatePath, $script:NvUtf8.GetBytes([string]$In.state)) }
    $sign = $In.signIn
    $old = $script:ChatqSignInSeam
    $script:ChatqSignInSeam = { $sign }.GetNewClosure()
    try {
        if ([string]$In.kind -eq 'closed') { return [bool](Test-ChatOverlayClosedByHand) }
        $before = Read-NvOverlayClosedBytes
        if ([string]$In.kind -in 'start', 'handoff') {
            if ([string]$In.kind -eq 'start') { [void](Show-ChatOverlayAtStart -Now ([int64]$In.now)) }
            else { Set-ChatOverlayHandoff -At ([int64]$In.now) }
            $after = Read-NvOverlayClosedBytes
            $s = Read-ChatqJson $script:ChatOverlayStatePath
            # the names in this case only, as both sides read them; none a null
            $o = [ordered]@{ written = ($after -ne $before) }
            foreach ($k in 'hidden', 'handoff', 'x', 'skin') {
                $o[$k] = $null
                $p = if ($s -is [System.Management.Automation.PSCustomObject]) { @($s.PSObject.Properties | Where-Object { $_.Name -ceq $k })[0] }
                if ($p) { $o[$k] = $p.Value }
            }
            return $o
        }
        $kept = $null
        switch ([string]$In.op) {
            'set' { $kept = [bool](Set-ChatOverlayClosed) }
            'clear' { Clear-ChatOverlayClosed }
            default { throw "no op '$($In.op)'" }
        }
        $after = Read-NvOverlayClosedBytes
        $s = Read-ChatqJson $script:ChatOverlayStatePath
        return [ordered]@{
            kept = $kept; written = ($after -ne $before)
            closedSignIn = (Get-ChatField $s 'closedSignIn'); x = (Get-ChatField $s 'x'); skin = (Get-ChatField $s 'skin')
        }
    }
    finally { $script:ChatqSignInSeam = $old }
}

Register-NvVector -Name 'overlay-closed' -About "the close by hand kept in overlay-state.json against this sign-in's start: read by the auto start (Test-ChatOverlayClosedByHand), within 2 s of it; kept (Set-ChatOverlayClosed) as a stop or the panel's close ends the host, lifted (Clear-ChatOverlayClosed) as one starts; the sign-in's start a seam (Get-ChatqSignInAt)" -Cases {
    $now = 1000000
    # --- closed ------------------------------------------------------------------
    $C = { param($name, $state, $sign) [ordered]@{ name = "closed: $name"; input = [ordered]@{ kind = 'closed'; state = $state; signIn = $sign } } }
    $m = { param($v) "{`"x`":10,`"closedSignIn`":$v}" }
    & $C 'no file' $null $now
    & $C 'this sign-in''s own' (& $m $now) $now
    & $C '1999 ms before: this one' (& $m ($now - 1999)) $now
    & $C '1999 ms after' (& $m ($now + 1999)) $now
    & $C '2000 ms before: a sign-in before' (& $m ($now - 2000)) $now
    & $C '2000 ms after' (& $m ($now + 2000)) $now
    & $C 'one long before' (& $m 1) $now
    & $C 'null: none' (& $m 'null') $now
    & $C 'no key' '{"x":10}' $now
    & $C 'the name in another case' "{`"ClosedSignIn`":$now}" $now
    & $C 'as a text' (& $m "`"$now`"") $now
    & $C 'a text with spaces round it' (& $m "`" $now `"") $now
    & $C 'a text that is no number: the cast throws' (& $m '"soon"') $now
    & $C 'a fraction, half to even: 2000 off' (& $m '998000.5') $now
    & $C 'a fraction, half to even: 1998 off' (& $m '998001.5') $now
    & $C 'a bool' (& $m 'true') $now
    & $C 'past int64 when taken from it' (& $m '"-9223372036854775808"') $now
    & $C 'no sign-in known' (& $m $now) $null
    & $C 'a sign-in of 0 is none' (& $m 0) 0
    & $C 'a file that is no object' '5' $now
    & $C 'a file in no shape' '{"closedSignIn":' $now
    # --- mark --------------------------------------------------------------------
    $K = { param($name, $op, $state, $sign) [ordered]@{ name = "mark: $name"; input = [ordered]@{ kind = 'mark'; op = $op; state = $state; signIn = $sign } } }
    & $K 'set, no file' 'set' $null 42
    & $K 'set over a mark before, the rest kept' 'set' '{"x":10,"skin":"k","closedSignIn":7}' 42
    & $K 'set, the name in another case' 'set' '{"x":10,"CLOSEDSIGNIN":7}' 42
    & $K 'set with no sign-in: nothing kept' 'set' '{"x":10}' $null
    & $K 'set with a sign-in of 0' 'set' '{"x":10}' 0
    & $K 'set over a file that is no object' 'set' '5' 42
    & $K 'set over a file in no shape' 'set' '[1,' 42
    & $K 'clear, no file' 'clear' $null 42
    & $K 'clear, no mark: not written' 'clear' '{"x":1}' 42
    & $K 'clear, a null mark: not written' 'clear' '{"x":1,"closedSignIn":null}' 42
    & $K 'clear, a mark, the rest kept' 'clear' '{"x":1,"closedSignIn":7,"skin":"k"}' 42
    & $K 'clear, a mark of 0 in another case' 'clear' '{"x":1,"CLOSEDSIGNIN":0}' 42
    & $K 'clear, a mark of false' 'clear' '{"closedSignIn":false}' 42
    & $K 'clear, an empty text' 'clear' '{"closedSignIn":""}' 42
    & $K 'clear with no sign-in known' 'clear' '{"closedSignIn":7}' $null
    & $K 'clear, a file in no shape: not written' 'clear' '[1,' 42
    # --- start: the hide lifted unless a restart's stamp is fresh -----------------
    $S = { param($name, $state) [ordered]@{ name = "start: $name"; input = [ordered]@{ kind = 'start'; state = $state; now = $now } } }
    $h = { param($hid, $at) $t = '{"x":10,"hidden":' + $hid; if ($null -ne $at) { $t += ',"handoff":' + $at }; $t + '}' }
    & $S 'no file' $null
    & $S 'shown, no stamp: not written' (& $h 'false' $null)
    & $S 'hidden, no stamp: shown' (& $h 'true' $null)
    & $S 'hidden, a stamp just now: kept, the stamp dropped' (& $h 'true' ($now - 1))
    & $S 'hidden, a stamp 2 min old: kept' (& $h 'true' ($now - 120000))
    & $S 'hidden, a stamp past 2 min: shown' (& $h 'true' ($now - 120001))
    & $S 'hidden, a stamp 10 s ahead: kept' (& $h 'true' ($now + 10000))
    & $S 'hidden, a stamp past 10 s ahead: shown' (& $h 'true' ($now + 10001))
    & $S 'shown, a stale stamp: dropped' (& $h 'false' 1)
    & $S 'hidden, a stamp as a text' (& $h 'true' "`"$($now - 5)`"")
    & $S 'hidden, a stamp that is no number: shown' (& $h 'true' '"soon"')
    & $S 'hidden, a null stamp: shown' (& $h 'true' 'null')
    & $S 'hidden null: not written' (& $h 'null' $null)
    & $S 'hidden 0 is a hide' (& $h '0' $null)
    & $S 'hidden in another case is none' "{`"x`":10,`"Hidden`":true}"
    & $S 'no hidden key, a stamp: dropped' "{`"x`":10,`"handoff`":$now}"
    & $S 'a file that is no object' '5'
    & $S 'a file in no shape' '{"hidden":'
    # --- handoff: a restarting host's stamp ----------------------------------------
    $H = { param($name, $state) [ordered]@{ name = "handoff: $name"; input = [ordered]@{ kind = 'handoff'; state = $state; now = $now } } }
    & $H 'no file: none made' $null
    & $H 'the rest kept' '{"x":10,"hidden":true,"skin":"k"}'
    & $H 'over a stamp before' '{"x":10,"handoff":7}'
    & $H 'a file that is no object: left' '5'
    & $H 'a file in no shape: left' '{"x":'
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    return (Invoke-NvOverlayClosed $In)
}
