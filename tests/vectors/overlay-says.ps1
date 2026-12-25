# tests/vectors/overlay-says.ps1: native/vectors/overlay-says.json, the
# panel's opened verb as the PowerShell headless host carries it out, as the
# Rust host ports it (native/overlay/collect/src/host/says.rs). Kinds:
# - codes: per exit code, Get-ChatOverlayOpenBalloon's words and
#   Get-ChatOverlayRaisePlan's Words;
# - say: Get-ChatOverlayOpenSay of a title, a state and a list of codes;
# - find: Find-ChatOverlayRow of a snapshot and a list of keys - each row's
#   key, or null;
# - opened: Invoke-ChatOverlayPanelVerb's opened verbs in turn on a host
#   started at 1000, this pass's snapshot and the one before, the unread
#   dots held - per verb what it returned, then the events, the unread left
#   (sorted) and the lines logged.

$script:OverlaySaysNow = '2026-10-29T03:00:00Z'

function Invoke-NvOverlaySaysOpened($In) {
    function Write-ChatOverlayLog { param($Message, [switch]$Always) $script:OverlaySaysLog.Add([string]$Message) }
    $script:OverlaySaysLog = [System.Collections.Generic.List[string]]::new()
    $unread = @{}
    foreach ($u in @($In.unread)) { $unread[[string]$u] = $true }
    $H = @{ Events = [System.Collections.Generic.List[object]]::new(); EventBase = 1000; EventN = 0; Ctx = @{ Unread = $unread }; Snap = $In.before }
    $said = @(foreach ($v in @($In.verbs)) { [bool](Invoke-ChatOverlayPanelVerb $H ([string]$v) $In.snap) })
    $left = [string[]]@($unread.Keys)
    [Array]::Sort($left, [StringComparer]::Ordinal)
    return [ordered]@{ said = $said; events = @($H.Events); unread = $left; log = $script:OverlaySaysLog.ToArray() }
}

Register-NvVector -Name 'overlay-says' -About "the panel's opened verb as the headless host carries it out (Invoke-ChatOverlayPanelVerb): the row found (Find-ChatOverlayRow), the unread dot cleared, the tray's words as a balloon (Get-ChatOverlayOpenBalloon, Get-ChatOverlayRaisePlan) and the said marker (Get-ChatOverlayOpenSay) as events; a host started at 1000, now $($script:OverlaySaysNow)" -Cases {
    $ko = [string][char]0xD55C + [string][char]0xAE00
    $codes = @(0, 1, 10, 15, 16, 20, 21, 25, 26, 30, 40, 41, 42, 43, 50, 99, -1, -12345, 99999)
    # --- codes -----------------------------------------------------------------
    [ordered]@{ name = 'codes: every code an open ends with, and some no child gives'; input = [ordered]@{ kind = 'codes'; codes = $codes } }
    # --- say -------------------------------------------------------------------
    $S = { param($name, $title, $state, $list) [ordered]@{ name = "say: $name"; input = [ordered]@{ kind = 'say'; title = $title; state = $state; codes = @($list) } } }
    & $S 'done, by code' 'Fix the build' 'done' $codes
    & $S 'behind, late and nostart take no code' 'Fix the build' 'behind' @(0, 41)
    & $S 'late' 'Fix the build' 'late' @(0)
    & $S 'nostart' 'Fix the build' 'nostart' @(0)
    & $S 'no title' '' 'done' @(0, 25)
    & $S 'a title past 40, white space in runs' ("  a`t`tlong   title " + ('x' * 50)) 'done' @(0)
    & $S 'a title past ASCII, quotes in it' "$ko 'q' `"d`"" 'done' @(16)
    & $S 'a state of no kind is done' 'T' 'busy2' @(0, 21)
    # --- find ------------------------------------------------------------------
    $F = { param($name, $snap, $keys) [ordered]@{ name = "find: $name"; input = [ordered]@{ kind = 'find'; snap = $snap; keys = @($keys) } } }
    $snap = [ordered]@{
        rows       = @([ordered]@{ key = 's:a'; title = 'row a' }, $null, [ordered]@{ key = 's:b'; title = 'row b' })
        recent     = @([ordered]@{ key = 'recent:c'; title = 'recent c' }, [ordered]@{ key = 's:a'; title = 'recent a' })
        recentMore = @([ordered]@{ key = 'recent:d'; title = 'more d' })
    }
    & $F 'rows, then recent, then recentMore; the first found' $snap @('s:a', 's:b', 'recent:c', 'recent:d', 'S:A', 's:x', '')
    & $F 'no snapshot' $null @('s:a')
    & $F 'a snapshot with no lists, or one row not in a list' ([ordered]@{ rows = [ordered]@{ key = 's:a'; title = 'one' } }) @('s:a', 's:b')
    & $F 'a key as a number' ([ordered]@{ rows = @([ordered]@{ key = 5 }) }) @('5')
    # --- opened ----------------------------------------------------------------
    $O = { param($name, $verbs, $snap, $before, $unread) [ordered]@{ name = "opened: $name"; input = [ordered]@{ kind = 'opened'; verbs = @($verbs); snap = $snap; before = $before; unread = @($unread) } } }
    $row = { param($key, $title, $sid) $r = [ordered]@{ key = $key; title = $title }; if ($null -ne $sid) { $r['sessionId'] = $sid }; $r }
    $now = [ordered]@{ rows = @((& $row 's:abc' 'Fix the build' 'abc'), (& $row 's:def' 'Ship it' 'DEF')); recent = @(); recentMore = @() }
    $gone = [ordered]@{ rows = @(); recent = @((& $row 's:old' 'Gone since' 'old-session-id-0123')); recentMore = @() }
    & $O 'ended 0: the dot cleared, no balloon, opened' @('opened s:abc 0') $now $null @('abc', 'zzz')
    & $O 'the codes that clear the dot, and those that do not' @('opened s:abc 25', 'opened s:def 40', 'opened s:abc 10', 'opened s:def 41') $now $null @('abc', 'def', 'other')
    & $O 'in front: what it does there' @('opened s:abc 0 front', 'opened s:abc 25 front', 'opened s:abc 40 front', 'opened s:abc 42 front', 'opened s:abc 26 front', 'opened s:abc 15 front', 'opened s:abc 10 front') $now $null @()
    & $O 'behind, none and looking' @('opened s:abc 0 behind', 'opened s:abc 41 behind', 'opened s:abc 0 none', 'opened s:abc 0 looking') $now $null @('abc')
    & $O 'the panel''s words: behind, late, nostart' @('opened s:abc behind', 'opened s:abc late', 'opened s:abc nostart') $now $null @('abc')
    & $O 'a row gone since the click: the pass before' @('opened s:old 0') $now $gone @('old-session-id-0123')
    & $O 'no row: the session from the key, in any case' @('opened s:0123456789abcdef 0', 'opened S:xyz 25', 'opened recent:q 0') $null $null @('0123456789abcdef', 'XYZ', 'q')
    & $O 'a row with no session id: nothing cleared' @('opened s:nos 0') ([ordered]@{ rows = @((& $row 's:nos' 'No session' $null)) }) $null @('nos')
    & $O 'a negative code, one of no kind' @('opened s:abc -1', 'opened s:abc 99999 front') $now $null @()
    & $O 'a key that is a row''s in another case is not it' @('opened S:ABC 0') $now $null @('abc')
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    Use-NvTimeZone 'Korea Standard Time' {
        Use-NvClock $script:OverlaySaysNow {
            $script:OverlaySaysOut = switch ([string]$In.kind) {
                'codes' {
                    , @(foreach ($c in @($In.codes)) {
                            $p = Get-ChatOverlayRaisePlan ([int]$c)
                            [ordered]@{ code = [int]$c; balloon = (Get-ChatOverlayOpenBalloon ([int]$c)); words = $(if ($p) { [int]$p.Words } else { $null }) }
                        })
                }
                'say' {
                    , @(foreach ($c in @($In.codes)) {
                            $s = Get-ChatOverlayOpenSay ([string]$In.title) ([string]$In.state) ([int]$c)
                            [ordered]@{ kind = $s.Kind; text = $s.Text; tone = $s.Tone; keep = $s.Keep }
                        })
                }
                'find' {
                    , @(foreach ($k in @($In.keys)) {
                            $r = Find-ChatOverlayRow $In.snap ([string]$k)
                            if ($r) { [string]$r.title } else { $null }
                        })
                }
                'opened' { Invoke-NvOverlaySaysOpened $In }
                default { throw "no kind '$($In.kind)'" }
            }
        }
    }
    $r = $script:OverlaySaysOut
    $script:OverlaySaysOut = $null
    if ([string]$In.kind -eq 'opened') { return $r }
    return , @($r)
}
