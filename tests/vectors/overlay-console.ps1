# tests/vectors/overlay-console.ps1: native/vectors/overlay-console.json, the
# pure parts of the console that the Slint port (native/overlay/src/console/)
# must answer as the WPF console did: one `kind` per row of
# docs/console-slint-spec.md 5.1 "The V kinds and their PowerShell source".
# The Rust side is console::model, one file per kind, each read by its own
# cargo test through console::testkit.
#
# Write it again after changing a function a kind pins, or a kind's cases:
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File tests\vectors.ps1 -Only overlay-console -Write
#   pwsh       -NoProfile -File tests/vectors.ps1 -Only overlay-console -Write
#
# then the same two without -Write (exit code = files that differ), then
#   cargo test --manifest-path native/overlay/Cargo.toml -p chatq-overlay console
#
# A KIND IS TWO FUNCTIONS, NAMED BY ITS KIND, and nothing else here changes:
#   Get-NvConsoleCases_<kind>   outputs [ordered]@{ name; input } per case,
#                               the input starting kind = '<kind>' (use
#                               New-NvConsoleCase)
#   Get-NvConsoleAnswer_<kind>  param($In): the one answer, from the real
#                               function; $In is the input as read back from
#                               JSON, its numbers cast ([int], [double])
# The vector finds the pairs by name, in kind order, so appending a kind
# touches no other kind's lines. Where the two PowerShells answer differently,
# or a culture or zone matters, pin it as overlay-clock.ps1 does (Use-NvTimeZone,
# Use-NvCulture) and say so in the kind's own comment.

# The oracle: the console's pure functions, frozen from the WPF console's source
. (Join-Path $PSScriptRoot 'oracle\console.ps1')

function New-NvConsoleCase([string]$Kind, [string]$Label, $Fields) {
    $in = [ordered]@{ kind = $Kind }
    foreach ($k in $Fields.Keys) { $in[$k] = $Fields[$k] }
    return [ordered]@{ name = "$Kind $Label"; input = $in }
}

# --- placement: Get-ChatConsolePlacement ---------------------------------------
# input: panel [x y w h], saved null or {w, h, [units]}, area {x, y, w, h}, and
# any of width, height, minWidth, minHeight, scale (left out = the function's
# own default). answer: {x, y, w, h}, screen pixels. Math.Round is banker's:
# the .5 cases pin that Rust rounds ties to even.
function New-NvConsolePlacementCase([string]$Label, $Panel, $Saved, $Area, $Extra) {
    $f = [ordered]@{ panel = @($Panel); saved = $Saved; area = [ordered]@{ x = $Area[0]; y = $Area[1]; w = $Area[2]; h = $Area[3] } }
    if ($Extra) { foreach ($k in $Extra.Keys) { $f[$k] = $Extra[$k] } }
    return New-NvConsoleCase 'placement' $Label $f
}

function Get-NvConsoleCases_placement {
    $scr = @(0, 0, 1536, 816)
    $px = [ordered]@{ w = 900; h = 600 }
    New-NvConsolePlacementCase 'new, grown from the panel corner' @(1100, 100, 380, 200) $null $scr $null
    New-NvConsolePlacementCase 'saved size, no units key: pixels' @(1100, 100, 380, 200) $px $scr $null
    New-NvConsolePlacementCase 'saved size, units false: pixels' @(1400, 20, 100, 200) ([ordered]@{ w = 1000; h = 700; units = $false }) $scr ([ordered]@{ scale = 1.5 })
    New-NvConsolePlacementCase 'saved units at 150 percent' @(1400, 20, 100, 200) ([ordered]@{ w = 800; h = 500; units = $true }) $scr ([ordered]@{ width = 1470; height = 1020; minWidth = 960; minHeight = 630; scale = 1.5 })
    New-NvConsolePlacementCase 'saved units at 100 percent' @(1400, 20, 100, 200) ([ordered]@{ w = 800; h = 500; units = $true }) $scr ([ordered]@{ scale = 1.0 })
    New-NvConsolePlacementCase 'units ignored without a scale (1.0)' @(1400, 20, 100, 200) ([ordered]@{ w = 800; h = 500; units = $true }) $scr $null
    New-NvConsolePlacementCase 'panel at the left: pushed right, and up from the foot' @(200, 300, 380, 200) $null $scr $null
    New-NvConsolePlacementCase 'panel right of the screen: pushed left' @(1500, 100, 380, 200) $null $scr $null
    New-NvConsolePlacementCase 'panel above the screen: held to its top' @(1100, -50, 380, 200) $null $scr $null
    New-NvConsolePlacementCase 'panel below the screen: pushed up' @(1100, 900, 380, 200) $null $scr $null
    New-NvConsolePlacementCase 'screen smaller than the console, off the origin' @(500, 50, 300, 100) $null @(-800, 0, 800, 600) $null
    New-NvConsolePlacementCase 'second monitor to the right' @(2600, 40, 380, 200) $null @(1536, 0, 1920, 1040) $null
    New-NvConsolePlacementCase 'second monitor above, negative y' @(300, -900, 380, 200) $null @(0, -1080, 1920, 1040) $null
    New-NvConsolePlacementCase 'saved under the window least is raised to it' @(1100, 500, 380, 200) ([ordered]@{ w = 640; h = 420 }) $scr ([ordered]@{ minWidth = 960; minHeight = 630 })
    New-NvConsolePlacementCase 'least above the screen: the screen wins' @(1100, 100, 380, 200) $null @(0, 0, 800, 600) ([ordered]@{ minWidth = 1000; minHeight = 700 })
    New-NvConsolePlacementCase 'saved w 399 is ignored' @(1100, 100, 380, 200) ([ordered]@{ w = 399; h = 600 }) $scr $null
    New-NvConsolePlacementCase 'saved h 299 is ignored' @(1100, 100, 380, 200) ([ordered]@{ w = 900; h = 299 }) $scr $null
    New-NvConsolePlacementCase 'saved exactly 400 by 300 is kept' @(1100, 100, 380, 200) ([ordered]@{ w = 400; h = 300 }) $scr $null
    New-NvConsolePlacementCase 'saved wider than the screen is capped' @(1100, 100, 380, 200) ([ordered]@{ w = 4000; h = 3000 }) $scr $null
    New-NvConsolePlacementCase 'width and height given' @(1100, 100, 380, 200) $null $scr ([ordered]@{ width = 700; height = 500 })
    New-NvConsolePlacementCase 'half pixel rounds to even, down (502.5)' @(1400, 20, 100, 200) ([ordered]@{ w = 402; h = 400; units = $true }) $scr ([ordered]@{ scale = 1.25 })
    New-NvConsolePlacementCase 'half pixel rounds to even, up (507.5)' @(1400, 20, 100, 200) ([ordered]@{ w = 406; h = 401; units = $true }) $scr ([ordered]@{ scale = 1.25 })
    New-NvConsolePlacementCase 'half pixel in x and y from a fractional area' @(1100, 100, 380, 200) $null @(0.5, 0.5, 1535.5, 815.5) $null
    New-NvConsolePlacementCase 'fractional saved size in pixels' @(1100, 100, 380, 200) ([ordered]@{ w = 900.5; h = 600.5 }) $scr $null
    # what Read-ChatConsoleState hands over for a fresh install: w and h present and null
    New-NvConsolePlacementCase 'saved w and h null: the default size' @(1100, 100, 380, 200) ([ordered]@{ w = $null; h = $null }) $scr $null
    New-NvConsolePlacementCase 'saved w and h null, units true' @(1100, 100, 380, 200) ([ordered]@{ w = $null; h = $null; units = $true }) $scr ([ordered]@{ scale = 1.5 })
    New-NvConsolePlacementCase 'saved empty: the default size' @(1100, 100, 380, 200) ([ordered]@{}) $scr $null
    New-NvConsolePlacementCase 'saved w only' @(1100, 100, 380, 200) ([ordered]@{ w = 900 }) $scr $null
    New-NvConsolePlacementCase 'saved w null, h kept' @(1100, 100, 380, 200) ([ordered]@{ w = $null; h = 600 }) $scr $null
    New-NvConsolePlacementCase 'saved h null, w kept' @(1100, 100, 380, 200) ([ordered]@{ w = 900; h = $null }) $scr $null
}

function Get-NvConsoleAnswer_placement($In) {
    $a = @{ Panel = [int[]]@($In.panel | ForEach-Object { [int]$_ }) }
    $a.Saved = $In.saved
    $a.Area = [pscustomobject]@{ X = [double]$In.area.x; Y = [double]$In.area.y; Width = [double]$In.area.w; Height = [double]$In.area.h }
    foreach ($k in 'Width', 'Height', 'MinWidth', 'MinHeight', 'Scale') {
        $p = $In.PSObject.Properties[$k]
        if ($p) { $a[$k] = [double]$p.Value }
    }
    $r = Get-ChatConsolePlacement @a
    return [ordered]@{ x = [int]$r.X; y = [int]$r.Y; w = [int]$r.W; h = [int]$r.H }
}

# --- state: Read-ChatConsoleState ----------------------------------------------
# input: what console-state.json holds, as one of
#   (no key)       the file is missing
#   file           an object, written as JSON (ConvertTo-Json)
#   raw            the file's text exactly (damaged, empty, "null")
# and bom: true to write it with a UTF-8 byte order mark. The function reads
# the file in a sandboxed data/ (Enter-NvData). answer: the state as it
# returns, every property in file order with the defaults added at the end:
# x and y dropped, w h draft null, max and units a [bool] of what was there,
# left 300, queue 230, folders []. A top-level value that is not an object
# (5, [1]) is not a case: PowerShell stops on it (Add-Member on a number) and
# 5.1 and Core differ on an array, so the port's answer there is its own.
# Numbers are whole or end in .5 so both editions write them alike. Not a
# case either: JSON only Core's reader forgives (a comma after the last key
# read as {"w": 900} on Core, {} on 5.1); Save-ChatqJson never writes it.
function New-NvConsoleStateCase([string]$Label, $File, [string]$Raw, [bool]$Bom, [bool]$Missing) {
    $f = [ordered]@{}
    if (-not $Missing) {
        if ($null -ne $Raw -and $Raw -ne '<file>') { $f.raw = $Raw } else { $f.file = $File }
    }
    if ($Bom) { $f.bom = $true }
    return New-NvConsoleCase 'state' $Label $f
}

function Get-NvConsoleCases_state {
    $draft = [ordered]@{
        target = [ordered]@{ Kind = 'session'; Id = 'abc-123'; Provider = 'claude'; Title = (U '\ud55c\uad6d\uc5b4 \ud83d\ude00'); Project = 'proj'; Cwd = 'C:\work'; Path = 'C:\work\a.jsonl' }
        text = (U 'hello \ud55c\uad6d\uc5b4 \ud83d\ude00 world')
        files = @([ordered]@{ Name = 'a.png'; Path = 'C:\x\a.png'; Dir = 'C:\x'; Size = 1234 })
        when = 'at'; whenValue = '2026-12-01 09:00'; mode = 'plan'; model = 'opus'; sandbox = 'none'
        newCwd = 'C:\new'; newName = (U '\uc774\ub984')
    }
    $none = '<file>'
    New-NvConsoleStateCase 'file missing' $null $none $false $true
    New-NvConsoleStateCase 'empty object: every default' ([ordered]@{}) $none $false $false
    New-NvConsoleStateCase 'units true, everything saved' ([ordered]@{ w = 1470; h = 1020; max = $false; units = $true; left = 320; queue = 240; folders = @('C:\a', (U 'C:\\\ud55c\uad6d\\\ud83d\ude00')); draft = $draft }) $none $false $false
    New-NvConsoleStateCase 'no units key: pixels, units false' ([ordered]@{ w = 900; h = 600; max = $true; left = 310; queue = 200 }) $none $false $false
    New-NvConsoleStateCase 'x and y dropped, the rest kept in order' ([ordered]@{ x = 100; w = 800; y = -20; h = 500; units = $true }) $none $false $false
    New-NvConsoleStateCase 'x alone dropped' ([ordered]@{ x = 5 }) $none $false $false
    New-NvConsoleStateCase 'y alone dropped' ([ordered]@{ y = 5; max = $true }) $none $false $false
    New-NvConsoleStateCase 'only max: the rest defaulted' ([ordered]@{ max = $true }) $none $false $false
    New-NvConsoleStateCase 'only a draft' ([ordered]@{ draft = $draft }) $none $false $false
    New-NvConsoleStateCase 'draft null kept' ([ordered]@{ draft = $null; w = 700 }) $none $false $false
    New-NvConsoleStateCase 'w and h null kept, present' ([ordered]@{ w = $null; h = $null }) $none $false $false
    New-NvConsoleStateCase 'fractional and negative sizes kept as they are' ([ordered]@{ w = 399.5; h = -1; left = 0.5; queue = 0 }) $none $false $false
    New-NvConsoleStateCase 'left and queue 0 are kept, not defaulted' ([ordered]@{ left = 0; queue = 0 }) $none $false $false
    New-NvConsoleStateCase 'left null is kept, not defaulted' ([ordered]@{ left = $null; queue = $null }) $none $false $false
    New-NvConsoleStateCase 'left and queue as text are kept' ([ordered]@{ left = 'wide'; queue = '12' }) $none $false $false
    New-NvConsoleStateCase 'whole number past 32 bits' ([ordered]@{ w = 4294967296; h = 9007199254740991 }) $none $false $false
    New-NvConsoleStateCase 'max text yes is true' ([ordered]@{ max = 'yes'; units = 'true' }) $none $false $false
    New-NvConsoleStateCase 'max text false is still true' ([ordered]@{ max = 'false'; units = '0' }) $none $false $false
    New-NvConsoleStateCase 'max empty text is false' ([ordered]@{ max = ''; units = '' }) $none $false $false
    New-NvConsoleStateCase 'max number 1 and 0' ([ordered]@{ max = 1; units = 0 }) $none $false $false
    New-NvConsoleStateCase 'max number 0.5 and -3 are true' ([ordered]@{ max = 0.5; units = -3 }) $none $false $false
    New-NvConsoleStateCase 'max and units null are false' ([ordered]@{ max = $null; units = $null }) $none $false $false
    New-NvConsoleStateCase 'max object is true' ([ordered]@{ max = [ordered]@{}; units = [ordered]@{ a = 0 } }) $none $false $false
    New-NvConsoleStateCase 'max empty array is false' ([ordered]@{ max = @(); units = @() }) $none $false $false
    New-NvConsoleStateCase 'max array of one follows its element' ([ordered]@{ max = @(0); units = @(1) }) $none $false $false
    New-NvConsoleStateCase 'max array of two is true' ([ordered]@{ max = @(0, 0); units = @($false, $false) }) $none $false $false
    New-NvConsoleStateCase 'folders absent: empty list' ([ordered]@{ w = 500 }) $none $false $false
    New-NvConsoleStateCase 'folders empty list' ([ordered]@{ folders = @() }) $none $false $false
    New-NvConsoleStateCase 'folders null is kept' ([ordered]@{ folders = $null }) $none $false $false
    New-NvConsoleStateCase 'folders one name' ([ordered]@{ folders = @('C:\only') }) $none $false $false
    New-NvConsoleStateCase 'folders as a bare string is kept' ([ordered]@{ folders = 'C:\only' }) $none $false $false
    New-NvConsoleStateCase 'unknown keys pass through, new ones last' ([ordered]@{ zeta = 1; alpha = [ordered]@{ b = @(1, 2) }; w = 640 }) $none $false $false
    New-NvConsoleStateCase 'hangul and astral in a folder and a key' ([ordered]@{ folders = @((U 'D:\\\uc791\uc5c5\\\ud83d\ude00')); (U '\ud55c') = (U '\ud83d\ude00') }) $none $false $false
    New-NvConsoleStateCase 'with a byte order mark' ([ordered]@{ w = 810; h = 540; units = $true }) $none $true $false
    New-NvConsoleStateCase 'keys in other case are the same keys' $null '{"X":1,"Max":true,"W":5,"Left":7,"Folders":[1]}' $false $false
    New-NvConsoleStateCase 'keys in capitals' $null '{"Y":5,"DRAFT":null,"UNITS":1,"H":3,"QUEUE":9,"MAX":"x"}' $false $false
    New-NvConsoleStateCase 'a key in other case is kept under its own name' $null '{"Units":0,"zeta":1}' $false $false
    New-NvConsoleStateCase 'damaged: cut short' $null '{"w": 900, "h": 6' $false $false
    New-NvConsoleStateCase 'damaged: not json' $null 'this is not json' $false $false
    New-NvConsoleStateCase 'empty file' $null '' $false $false
    New-NvConsoleStateCase 'blanks only' $null '   ' $false $false
    New-NvConsoleStateCase 'json null' $null 'null' $false $false
}

function Get-NvConsoleAnswer_state($In) {
    $null = Enter-NvData 'overlay-console-state'
    $path = $script:ChatConsoleStatePath
    $text = $null
    if ($In.PSObject.Properties['raw']) { $text = [string]$In.raw }
    elseif ($In.PSObject.Properties['file']) { $text = ConvertTo-Json -InputObject $In.file -Depth 10 }
    if ($null -ne $text) {
        $bom = [bool]($In.PSObject.Properties['bom'] -and $In.bom)
        [System.IO.File]::WriteAllText($path, $text, (New-Object System.Text.UTF8Encoding($bom)))
    }
    $s = Read-ChatConsoleState
    $o = [ordered]@{}
    foreach ($p in $s.PSObject.Properties) { $o[$p.Name] = $p.Value }
    return $o
}

# --- when: ConvertFrom-ChatConsoleWhen ----------------------------------------
# input: when (the chip: next, now, turn, at, in, or anything else, which reads
# as in), value (the field's text; null or left out = none), now ("HH:mm:ss.fff",
# the clock's time of day) and date (the clock's day, "yyyy-MM-dd"; left out =
# the PC's own today). answer: {error, notBefore, first, sendNow}; notBefore is
# null or {days, time}: the job's not-before as whole days after the clock's
# day, and its time of day "HH:mm:ss.fff". Relative, because [datetime]::TryParse
# of a bare time takes its day from DateTime.Now, which no clock seam reaches
# (Use-NvTimeZone says so): a case with no date runs on the PC's real day and
# says only how many days on from it. A case that names a day in the value
# gives a fixed date too. Culture en-US (TryParse reads it); the port reads the
# forms the cases use, not every form .NET does. No zone: the function adds to
# wall-clock times and compares them, so a DST change never enters.
# Fractions of a millisecond that 5.1 and Core treat alike (under half one) only. No case
# of a bare "24:00": TryParse refuses it on 5.1 and reads it as the next
# midnight on Core, and one port cannot answer both.
# No case with the chip at: the Slint console has no At choice (D27 of
# docs/console-slint-spec.md), so the port reads at as in; the PowerShell still
# answers it as At, so such a case would differ. The Rust unit test in
# native/overlay/src/console/model/when.rs holds that. chatq -At and its cases
# stay in jobs-when.
function Get-NvConsoleCases_when {
    $now = '10:00:00.000'
    $d = '2026-11-30'
    function Add-WhenCase([string]$Label, $When, $Value, [string]$Clock = $now, $Date = $null, [switch]$NoValue) {
        $f = [ordered]@{ when = $When }
        if (-not $NoValue) { $f.value = $Value }
        $f.now = $Clock
        if ($Date) { $f.date = $Date }
        New-NvConsoleCase 'when' $Label $f
    }
    # the choices that hold no time
    Add-WhenCase 'next' 'next' $null
    Add-WhenCase 'next ignores the value' 'next' 'garbage'
    Add-WhenCase 'now, a draft kept before 0.10.2' 'now' '13:00'
    Add-WhenCase 'NEXT in capitals' 'NEXT' $null
    Add-WhenCase 'Now mixed case' 'Now' '2h'
    Add-WhenCase 'turn' 'turn' $null
    Add-WhenCase 'turn ignores the value' 'turn' '99h'
    Add-WhenCase 'Turn capitalised' 'Turn' ''
    # in: 90m, 2h, 1d
    Add-WhenCase 'in 90m' 'in' '90m'
    Add-WhenCase 'in 2h' 'in' '2h'
    Add-WhenCase 'in 1d' 'in' '1d'
    Add-WhenCase 'in 90, minutes by default' 'in' '90'
    Add-WhenCase 'in 45min' 'in' '45min'
    Add-WhenCase 'in 3hr' 'in' '3hr'
    Add-WhenCase 'in 2H in capitals' 'in' '2H'
    Add-WhenCase 'in 1D in capitals' 'in' '1D'
    Add-WhenCase 'in 5MIN in capitals' 'in' '5MIN'
    Add-WhenCase 'in 1.5h' 'in' '1.5h'
    Add-WhenCase 'in 0.5d' 'in' '0.5d'
    Add-WhenCase 'in 2.25m' 'in' '2.25m'
    Add-WhenCase 'in 0, now exactly' 'in' '0'
    Add-WhenCase 'in 0m' 'in' '0m'
    Add-WhenCase 'in 0.0h' 'in' '0.0h'
    Add-WhenCase 'in 007m, leading zeros' 'in' '007m'
    Add-WhenCase 'in spaces around' 'in' '  45m  '
    Add-WhenCase 'in a space before the unit' 'in' '2 h'
    Add-WhenCase 'in 1  d two spaces' 'in' '1  d'
    Add-WhenCase 'in with an ideographic space around' 'in' ((U '\u3000') + '30m' + (U '\u3000'))
    Add-WhenCase 'when empty reads as in' '' '30m'
    Add-WhenCase 'when null reads as in' $null '30m'
    Add-WhenCase 'when unknown reads as in' 'later' '30m'
    Add-WhenCase 'when left out reads as in' $null '30m' -NoValue
    Add-WhenCase 'in across midnight' 'in' '45m' '23:30:00.000'
    Add-WhenCase 'in to the last millisecond of the day' 'in' '1m' '23:58:59.999'
    Add-WhenCase 'in 2m across the year' 'in' '2m' '23:59:00.000' '2026-12-31'
    Add-WhenCase 'in 24h is a day on' 'in' '24h'
    Add-WhenCase 'in 1440m is a day on' 'in' '1440m'
    Add-WhenCase 'in 2900000d, near the end of 9999' 'in' '2900000d' $now '2026-11-30'
    Add-WhenCase 'in 3000000d, past the end of 9999' 'in' '3000000d' $now '2026-11-30'
    Add-WhenCase 'in 99999999999d overflows' 'in' '99999999999d' $now '2026-11-30'
    # in: not a time
    Add-WhenCase 'in empty' 'in' ''
    Add-WhenCase 'in no value' 'in' $null
    Add-WhenCase 'in left out' 'in' $null -NoValue
    Add-WhenCase 'in blanks only' 'in' '   '
    Add-WhenCase 'in abc' 'in' 'abc'
    Add-WhenCase 'in a minus' 'in' '-5m'
    Add-WhenCase 'in a plus' 'in' '+5m'
    Add-WhenCase 'in a comma for a point' 'in' '1,5h'
    Add-WhenCase 'in 1h30m' 'in' '1h30m'
    Add-WhenCase 'in a unit alone' 'in' 'h'
    Add-WhenCase 'in 5x' 'in' '5x'
    Add-WhenCase 'in 5 minutes written out' 'in' '5 minutes'
    Add-WhenCase 'in 1e3' 'in' '1e3'
    Add-WhenCase 'in a point alone' 'in' '.5h'
    Add-WhenCase 'in a trailing point' 'in' '5.h'
    Add-WhenCase 'in two points' 'in' '1.2.3h'
    Add-WhenCase 'in an Arabic-Indic digit, a number .NET reads and cannot add' 'in' ((U '\u0661') + 'h')
    Add-WhenCase 'in a clock time' 'in' '13:00'
    Add-WhenCase 'in Hangul' 'in' (U '\ud55c\uae00')
    Add-WhenCase 'in Hangul and an astral' 'in' (U '30\ubd84 \ud83d\ude00')
    Add-WhenCase 'in an astral alone' 'in' (U '\ud83d\ude00')
    Add-WhenCase 'in a unit after Hangul digits' 'in' (U '\uc77c\uc774h')
    Add-WhenCase 'in a tab inside' 'in' "2`th"
    # in: a part of a millisecond. Only a part under half a millisecond is a
    # case: AddMinutes, AddHours and AddDays round to the nearest ms on 5.1 and
    # cut off the rest on Core (0.00001m, 0.6 ms, is 1 ms and 0), so the one
    # port cannot answer a part over half. It rounds as 5.1 does, the edition
    # the console runs in.
    Add-WhenCase 'in 0.00000833m, 0.4998 ms' 'in' '0.00000833m'
    Add-WhenCase 'in 0.0000125h, 45 ms' 'in' '0.0000125h'
    Add-WhenCase 'in 0.0000000083h, 0.03 ms' 'in' '0.0000000083h'
    Add-WhenCase 'in 0.00000000578d, 0.4994 ms' 'in' '0.00000000578d'
    Add-WhenCase 'in 1.0000083m, a minute and 0.5 ms' 'in' '1.0000083m'
}

function Get-NvConsoleAnswer_when($In) {
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $day = if ($In.PSObject.Properties['date']) { [string]$In.date } else { [datetime]::Now.ToString('yyyy-MM-dd', $inv) }
    $at = [datetime]::ParseExact("$day $([string]$In.now)", 'yyyy-MM-dd HH:mm:ss.fff', $inv)
    # the stamp Use-NvClock takes: this PC's own offset at that wall time, so
    # the clock reads back as exactly $at
    $off = [System.TimeZoneInfo]::Local.GetUtcOffset($at)
    $stamp = $at.ToString('yyyy-MM-ddTHH:mm:ss.fff', $inv) + $(if ($off -lt [TimeSpan]::Zero) { '-' } else { '+' }) + $off.ToString('hh\:mm', $inv)
    $value = if ($In.PSObject.Properties['value']) { $In.value } else { $null }
    $r = Use-NvClock $stamp { Use-NvCulture 'en-US' { ConvertFrom-ChatConsoleWhen ([string]$In.when) $value } }
    $nb = $null
    if ($null -ne $r.NotBefore) {
        $nb = [ordered]@{
            days = [int](($r.NotBefore.Date - $at.Date).TotalDays)
            time = $r.NotBefore.TimeOfDay.ToString('hh\:mm\:ss\.fff', $inv)
        }
    }
    return [ordered]@{ error = $r.Error; notBefore = $nb; first = [bool]$r.First; sendNow = [bool]$r.SendNow }
}

# --- select: Select-ChatConsoleChats --------------------------------------------
# input: chats (a list of {id, title, project}; an entry may be null, and title
# or project null or left out), search (null = none), and max (left out = the
# function's own 0). answer: the ids of the chats kept, in order. The function
# lowers with ToLowerInvariant, a per-character map: the cases that pin it are
# the Greek capital sigma (a whole-string lowering would give a final sigma)
# and the Turkish dotted capital I.
function Get-NvConsoleCases_select {
    $chats = @(
        [ordered]@{ id = 'a'; title = 'Fix the Parser'; project = 'chatq' },
        [ordered]@{ id = 'b'; title = 'Write docs'; project = 'Chatq-Docs' },
        [ordered]@{ id = 'c'; title = (U '\ud55c\uae00 \uac80\uc0c9 \ud83d\ude00'); project = (U '\ud504\ub85c\uc81d\ud2b8') },
        [ordered]@{ id = 'd'; title = 'Release notes'; project = (U 'proj \ud83d\ude00') }
    )
    function Add-SelectCase([string]$Label, $List, $Search, $Max = $null) {
        $f = [ordered]@{ chats = @($List); search = $Search }
        if ($null -ne $Max) { $f.max = $Max }
        New-NvConsoleCase 'select' $Label $f
    }
    Add-SelectCase 'no search keeps all' $chats $null
    Add-SelectCase 'empty search keeps all' $chats ''
    Add-SelectCase 'blanks only keep all' $chats "  `t  "
    Add-SelectCase 'one word in a title' $chats 'parser'
    Add-SelectCase 'capitals in the search' $chats 'PARSER'
    Add-SelectCase 'capitals in the title' $chats 'fix the'
    Add-SelectCase 'one word in a project' $chats 'docs'
    Add-SelectCase 'a part of a word' $chats 'rel'
    Add-SelectCase 'every word, title and project' $chats 'write chatq'
    Add-SelectCase 'every word: one missing' $chats 'write nothing'
    Add-SelectCase 'words in any order' $chats 'docs write'
    Add-SelectCase 'a word cut across the join is not found' $chats 'parserchatq'
    Add-SelectCase 'the title and project both searched' $chats 'chatq'
    Add-SelectCase 'spaces around and between' $chats '   fix    parser  '
    Add-SelectCase 'tab between words' $chats "fix`tparser"
    Add-SelectCase 'no-break space between words' $chats ('fix' + (U '\u00a0') + 'parser')
    Add-SelectCase 'ideographic space between words' $chats ((U '\ud55c\uae00\u3000\uac80\uc0c9'))
    Add-SelectCase 'a dot is not a pattern' $chats 'f.x'
    Add-SelectCase 'a star is not a pattern' $chats '*'
    Add-SelectCase 'nothing matches' $chats 'zzz'
    Add-SelectCase 'Hangul word' $chats (U '\uac80\uc0c9')
    Add-SelectCase 'Hangul word in the project' $chats (U '\ud504\ub85c')
    Add-SelectCase 'Hangul and project' $chats (U '\ud55c\uae00 \ud504\ub85c\uc81d\ud2b8')
    Add-SelectCase 'an astral in a title' $chats (U '\ud83d\ude00')
    Add-SelectCase 'an astral in a project and a word' $chats (U 'release \ud83d\ude00')
    Add-SelectCase 'max 2 of 4' $chats $null 2
    Add-SelectCase 'max 1 of the matches' $chats 'chatq' 1
    Add-SelectCase 'max 0 is no limit' $chats $null 0
    Add-SelectCase 'max -1 is no limit' $chats $null (-1)
    Add-SelectCase 'max over the count' $chats $null 99
    Add-SelectCase 'max with no match' $chats 'zzz' 3
    Add-SelectCase 'no chats' @() 'x'
    Add-SelectCase 'no chats, no search' @() $null
    $withNull = @($chats[0], $null, $chats[1])
    Add-SelectCase 'a null entry is skipped' $withNull $null
    Add-SelectCase 'a null entry is skipped, searched' $withNull 'chatq'
    Add-SelectCase 'title null' @([ordered]@{ id = 'n'; title = $null; project = 'only project' }) 'project'
    Add-SelectCase 'project null' @([ordered]@{ id = 'n'; title = 'only title'; project = $null }) 'title'
    Add-SelectCase 'both null, no search' @([ordered]@{ id = 'n'; title = $null; project = $null }) $null
    Add-SelectCase 'both null, a search' @([ordered]@{ id = 'n'; title = $null; project = $null }) 'x'
    Add-SelectCase 'both empty, blank search' @([ordered]@{ id = 'n'; title = ''; project = '' }) ' '
    Add-SelectCase 'title left out' @([ordered]@{ id = 'n'; project = 'p' }) 'p'
    Add-SelectCase 'project left out' @([ordered]@{ id = 'n'; title = 't' }) 't'
    Add-SelectCase 'both left out' @([ordered]@{ id = 'n' }) 'x'
    $odd = @(
        [ordered]@{ id = 's'; title = (U '\u039f\u0394\u039f\u03a3'); project = '' },
        [ordered]@{ id = 'i'; title = (U 'Istanbul \u0130'); project = '' },
        [ordered]@{ id = 'ss'; title = (U 'Stra\u00dfe'); project = '' }
    )
    Add-SelectCase 'capital sigma lowers to sigma, not final sigma' $odd (U '\u03bf\u03b4\u03bf\u03c3')
    Add-SelectCase 'a final sigma is not capital sigma' $odd (U '\u03bf\u03b4\u03bf\u03c2')
    Add-SelectCase 'dotted capital I' $odd 'istanbul i'
    Add-SelectCase 'dotted capital I as written' $odd (U '\u0130')
    Add-SelectCase 'dotted capital I, a plain i' $odd 'i'
    Add-SelectCase 'sharp s is not ss' $odd 'strasse'
    Add-SelectCase 'sharp s itself' $odd (U 'stra\u00dfe')
    Add-SelectCase 'dotted capital I alone, searched as i' @([ordered]@{ id = 'dot'; title = (U '\u0130'); project = '' }) 'i'
    Add-SelectCase 'dotted capital I alone, searched as itself' @([ordered]@{ id = 'dot'; title = (U '\u0130'); project = '' }) (U '\u0130')
    Add-SelectCase 'duplicate chats keep their order' @($chats[1], $chats[0], $chats[1]) 'chatq'
}

function Get-NvConsoleAnswer_select($In) {
    $a = @{ Chats = @($In.chats | ForEach-Object { $_ }); Search = $In.search }
    if ($In.PSObject.Properties['max']) { $a.Max = [int]$In.max }
    $r = @(Select-ChatConsoleChats @a)
    # two commas: the vector's Expect hands the answer on through ( ), which takes one level off
    return ,, @($r | ForEach-Object { [string]$_.id })
}

# --- preview: Get-ChatConsoleSendPreview ----------------------------------------
# input: target null or {kind, live, [provider]}; plan {error, notBefore,
# first, sendNow} (notBefore a "yyyy-MM-ddTHH:mm:ss" local time or null);
# block null or {type, until, [why]} (until likewise); ahead, watcher, now
# (same form) and running, and slots (the N the watcher runs with, 1 where the
# case has none). answer: the sentence. Plain local times, so no zone enters;
# ddd and MMM are the invariant culture's, as the function says them.
function Get-NvConsoleCases_preview {
    $now = '2026-11-30T10:00:00'
    function New-PvPlan($Error2 = $null, $NotBefore = $null, [bool]$First = $false, [bool]$SendNow = $false) {
        return [ordered]@{ error = $Error2; notBefore = $NotBefore; first = $First; sendNow = $SendNow }
    }
    function New-PvTarget([string]$Kind = 'chat', $Live = $null, $Provider = '<none>') {
        $t = [ordered]@{ kind = $Kind; live = $Live }
        if ($Provider -ne '<none>') { $t.provider = $Provider }
        return $t
    }
    function New-PvBlock($Type, $Until = $null, $Why = '<none>') {
        $b = [ordered]@{ type = $Type; until = $Until }
        if ($Why -ne '<none>') { $b.why = $Why }
        return $b
    }
    function Add-PvCase([string]$Label, $Target, $Plan, $Block = $null, [int]$Ahead = 0, [bool]$Watcher = $true, [int]$Running = 0, [string]$Clock = $now, [int]$Slots = 0) {
        $in = [ordered]@{ target = $Target; plan = $Plan; block = $Block; ahead = $Ahead; watcher = $Watcher; now = $Clock; running = $Running }
        if ($Slots -gt 0) { $in['slots'] = $Slots }
        New-NvConsoleCase 'preview' $Label $in
    }
    $chat = New-PvTarget
    $go = New-PvPlan $null $null $true $true
    $turn = New-PvPlan
    # no target, and a plan that refuses
    Add-PvCase 'no target' $null $turn
    Add-PvCase 'no target outranks a refused plan' $null (New-PvPlan 'give a time - 13:00')
    Add-PvCase 'a refused plan' $chat (New-PvPlan 'give a time - 13:00')
    Add-PvCase 'a refused plan outranks a block' $chat (New-PvPlan "'abc' is not a time - 90m, 2h or 1d") (New-PvBlock 'overloaded')
    Add-PvCase 'a refusal in Hangul and an astral' $chat (New-PvPlan (U "'\ud55c\uae00 \ud83d\ude00' is not a time - 13:00"))
    Add-PvCase 'an empty error is no error' $chat (New-PvPlan '' $null $true $true)
    # the plan's own time
    Add-PvCase 'not before: a time today' $chat (New-PvPlan $null '2026-11-30T14:05:00')
    Add-PvCase 'not before: a time earlier today' $chat (New-PvPlan $null '2026-11-30T08:00:00')
    Add-PvCase 'not before: tomorrow, by weekday' $chat (New-PvPlan $null '2026-12-01T09:30:00')
    Add-PvCase 'not before: five days on' $chat (New-PvPlan $null '2026-12-05T23:59:59')
    Add-PvCase 'not before: a week on, by date' $chat (New-PvPlan $null '2026-12-07T09:00:00')
    Add-PvCase 'not before: a day of one digit, by date' $chat (New-PvPlan $null '2027-01-05T09:00:00')
    Add-PvCase 'not before: a time passed, by weekday' $chat (New-PvPlan $null '2026-11-28T09:00:00')
    Add-PvCase 'not before: six days back, by date' $chat (New-PvPlan $null '2026-11-24T10:00:00')
    Add-PvCase 'not before: just under six days back' $chat (New-PvPlan $null '2026-11-24T10:00:01')
    Add-PvCase 'not before outranks a block' $chat (New-PvPlan $null '2026-11-30T14:05:00') (New-PvBlock 'overloaded' $null)
    Add-PvCase 'not before outranks a limit' $chat (New-PvPlan $null '2026-11-30T14:05:00') (New-PvBlock 'limit' '2026-11-30T12:00:00') 3
    Add-PvCase 'not before, new chat, no watcher' (New-PvTarget 'new') (New-PvPlan $null '2026-12-01T09:30:00') $null 0 $false
    # a provider outage
    Add-PvCase 'codex overloaded' (New-PvTarget 'chat' $null 'codex') $turn (New-PvBlock 'overloaded')
    Add-PvCase 'Codex in capitals, overloaded' (New-PvTarget 'chat' $null 'CODEX') $turn (New-PvBlock 'Overloaded')
    Add-PvCase 'claude overloaded' (New-PvTarget 'chat' $null 'claude') $turn (New-PvBlock 'overloaded')
    Add-PvCase 'no provider is claude, overloaded' $chat $turn (New-PvBlock 'overloaded')
    Add-PvCase 'provider null is claude, overloaded' (New-PvTarget 'chat' $null $null) $turn (New-PvBlock 'overloaded')
    Add-PvCase 'overloaded with a limit time still says overloaded' $chat $turn (New-PvBlock 'overloaded' '2026-11-30T12:00:00')
    Add-PvCase 'codex overloaded, a new chat' (New-PvTarget 'new' $null 'codex') $go (New-PvBlock 'overloaded') 0 $false
    # a refused login
    Add-PvCase 'login needed, no why' $chat $turn (New-PvBlock 'login needed')
    Add-PvCase 'login needed, why null' $chat $turn (New-PvBlock 'login needed' $null $null)
    Add-PvCase 'login needed, why empty' $chat $turn (New-PvBlock 'login needed' $null '')
    Add-PvCase 'login needed, why probe' $chat $turn (New-PvBlock 'login needed' $null 'probe')
    Add-PvCase 'login needed, why run' $chat $turn (New-PvBlock 'login needed' $null 'run')
    Add-PvCase 'login needed, why PROBE in capitals' $chat $turn (New-PvBlock 'login needed' $null 'PROBE')
    Add-PvCase 'login needed, why of its own' $chat $turn (New-PvBlock 'login needed' $null 'Codex login expired')
    Add-PvCase 'login needed, why in Hangul and an astral' $chat $turn (New-PvBlock 'login needed' $null (U '\ub85c\uadf8\uc778 \ub9cc\ub8cc \ud83d\ude00'))
    Add-PvCase 'login needed, in capitals' $chat $turn (New-PvBlock 'LOGIN NEEDED' $null 'x')
    Add-PvCase 'login needed outranks a limit time' $chat $turn (New-PvBlock 'login needed' '2026-11-30T12:00:00' 'x')
    # a probe that failed
    Add-PvCase 'probe failed, looked at again' $chat $turn (New-PvBlock 'probe failed' '2026-11-30T10:15:00')
    Add-PvCase 'probe failed, no time: the limit rules read on' $chat $turn (New-PvBlock 'probe failed' $null)
    Add-PvCase 'probe failed, no time, jobs ahead' $chat $turn (New-PvBlock 'probe failed' $null) 2
    Add-PvCase 'probe failed with a time passed still says it' $chat $turn (New-PvBlock 'probe failed' '2026-11-30T09:00:00')
    Add-PvCase 'probe failed with a morning time, one digit hour' $chat $turn (New-PvBlock 'probe failed' '2026-12-01T07:05:00') 0 $true 0 '2026-12-01T06:00:00'
    # a limit
    Add-PvCase 'limited until a time ahead' $chat $turn (New-PvBlock 'limit' '2026-11-30T12:00:00')
    Add-PvCase 'limited until 23:59: sends 00:00' $chat $turn (New-PvBlock 'limit' '2026-11-30T23:59:00')
    Add-PvCase 'limited until 09:09' $chat $turn (New-PvBlock 'limit' '2026-12-01T09:09:00')
    Add-PvCase 'limited, seconds are dropped' $chat $turn (New-PvBlock 'limit' '2026-11-30T12:00:59')
    Add-PvCase 'limited until the very second: not limited' $chat $turn (New-PvBlock 'limit' '2026-11-30T10:00:00')
    Add-PvCase 'limited until a second ahead' $chat $turn (New-PvBlock 'limit' '2026-11-30T10:00:01')
    Add-PvCase 'a limit passed' $chat $turn (New-PvBlock 'limit' '2026-11-30T09:00:00') 2
    Add-PvCase 'a block with no type and a time ahead' $chat $turn (New-PvBlock $null '2026-11-30T12:00:00')
    Add-PvCase 'a block with no time and no type' $chat $turn (New-PvBlock $null $null) 1
    Add-PvCase 'limited, a new chat' (New-PvTarget 'new') $go (New-PvBlock 'limit' '2026-11-30T12:00:00')
    Add-PvCase 'limited, the chat busy, send now' (New-PvTarget 'chat' 'busy') $go (New-PvBlock 'limit' '2026-11-30T12:00:00')
    # the queue
    Add-PvCase 'after the jobs ahead' $chat $turn $null 3
    Add-PvCase 'after 1 job ahead' $chat $turn $null 1
    Add-PvCase 'first, jobs ahead: goes first' $chat $go $null 3
    Add-PvCase 'first, jobs ahead, one running' $chat $go $null 3 $true 7
    Add-PvCase 'jobs ahead outrank a running one' $chat $turn $null 2 $true 7
    Add-PvCase 'one running, none ahead' $chat $turn $null 0 $true 12
    Add-PvCase 'running number 1' $chat $go $null 0 $true 1
    Add-PvCase 'a negative running number is still one' $chat $turn $null 0 $true -1
    Add-PvCase 'a negative ahead is none' $chat $turn $null -1
    Add-PvCase 'nothing ahead, nothing running' $chat $turn
    Add-PvCase 'nothing ahead, first' $chat $go
    # the target
    Add-PvCase 'a new chat' (New-PvTarget 'new') $turn
    Add-PvCase 'NEW in capitals' (New-PvTarget 'NEW') $turn
    Add-PvCase 'a new chat, no watcher' (New-PvTarget 'new') $turn $null 0 $false
    Add-PvCase 'a new chat, live busy: the new words only' (New-PvTarget 'new' 'busy') $go
    Add-PvCase 'live busy' (New-PvTarget 'chat' 'busy') $turn
    Add-PvCase 'live busy, send now' (New-PvTarget 'chat' 'busy') $go
    Add-PvCase 'live waiting' (New-PvTarget 'chat' 'waiting') $turn
    Add-PvCase 'live waiting, send now' (New-PvTarget 'chat' 'waiting') $go
    Add-PvCase 'live BUSY in capitals' (New-PvTarget 'chat' 'BUSY') $go
    Add-PvCase 'live idle' (New-PvTarget 'chat' 'idle') $turn
    Add-PvCase 'live idle, send now' (New-PvTarget 'chat' 'idle') $go
    Add-PvCase 'live cutoff' (New-PvTarget 'chat' 'cutoff') $turn
    Add-PvCase 'live null' (New-PvTarget 'chat' $null) $go
    Add-PvCase 'live something else' (New-PvTarget 'chat' 'gone') $go
    Add-PvCase 'live idle, no watcher, jobs ahead' (New-PvTarget 'chat' 'idle') $turn $null 4 $false
    Add-PvCase 'live busy, no watcher, running, limited' (New-PvTarget 'chat' 'busy') $go (New-PvBlock 'limit' '2026-11-30T12:00:00') 0 $false 3
    Add-PvCase 'no watcher' $chat $go $null 0 $false
    Add-PvCase 'another kind of target' (New-PvTarget 'session' 'idle') $turn
    # N jobs side by side: the words of a send that waits for a run say so
    Add-PvCase 'slots 3: waits for the run of its chat' $chat $go $null 0 $true 7 $now 3
    Add-PvCase 'slots 3: every slot taken, the first run' $chat $turn $null 0 $true 4 $now 3
    Add-PvCase 'slots 3: queued ahead, the run unsaid' $chat $turn $null 2 $true 4 $now 3
    Add-PvCase 'slots 3: nothing running' $chat $go $null 0 $true 0 $now 3
    Add-PvCase 'slots 8: a new chat, no watcher' (New-PvTarget 'new') $go $null 0 $false 9 $now 8
    Add-PvCase 'no limit: waits for the run of its chat' $chat $go $null 0 $true 7 $now 999
    Add-PvCase 'slots 1: the old words' $chat $go $null 0 $true 7 $now 1
}

function Get-NvConsoleAnswer_preview($In) {
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $dt = { param($s) if ($null -eq $s) { $null } else { [datetime]::ParseExact([string]$s, 'yyyy-MM-ddTHH:mm:ss', $inv) } }
    $a = @{ Ahead = [int]$In.ahead; Watcher = [bool]$In.watcher; Now = (& $dt $In.now); Running = [int]$In.running }
    if ($In.PSObject.Properties['slots']) { $a.Slots = [int]$In.slots }
    $a.Target = $null
    if ($null -ne $In.target) {
        $t = [ordered]@{ Kind = $In.target.kind; Live = $In.target.live }
        if ($In.target.PSObject.Properties['provider']) { $t.Provider = $In.target.provider }
        $a.Target = [pscustomobject]$t
    }
    $a.Plan = [pscustomobject]@{ Error = $In.plan.error; NotBefore = (& $dt $In.plan.notBefore); First = [bool]$In.plan.first; SendNow = [bool]$In.plan.sendNow }
    $a.Block = $null
    if ($null -ne $In.block) {
        $b = [ordered]@{ Type = $In.block.type; Until = (& $dt $In.block.until) }
        if ($In.block.PSObject.Properties['why']) { $b.Why = $In.block.why }
        $a.Block = [pscustomobject]$b
    }
    return [string](Get-ChatConsoleSendPreview @a)
}

# --- jobStatus: Get-ChatConsoleJobStatus ----------------------------------------
# input: job (the queue's fields it reads: state, result {reason}, startedAt,
# endedAt, auto, deferUntil, deferWhy, deferSince, provider, model, runModel,
# effortAtQueue, ultracode, effort; any may be null or left out), eta (null =
# none) and now ("yyyy-MM-ddTHH:mm:ss", local). answer: {text, tone}. Zone
# pinned to Korea Standard Time (no DST): the job's stamps are read as UTC
# ('Z') or with an offset and shown in local time. Stamps all end Z or an
# offset: a stamp with neither reads as UTC on 5.1 and is kept as it is on
# Core (ConvertFrom-Json turns it into a [datetime] itself), so one port cannot
# answer both and it is not a case. The words of a deferral and a run carry are
# built here from the same fields they are in the panel (Format-ChatOverlayDeferral,
# Format-ChatqRunCarry), so they are pinned through this kind.
function Get-NvConsoleCases_jobStatus {
    $now = '2026-11-30T10:00:00'
    function New-JsJob([string]$State, $Extra = $null) {
        $j = [ordered]@{ state = $State; result = $null; startedAt = $null; endedAt = $null }
        if ($Extra) { foreach ($k in $Extra.Keys) { $j[$k] = $Extra[$k] } }
        return $j
    }
    function Add-JsCase([string]$Label, $Job, $Eta = '<none>', [string]$Clock = $now) {
        $f = [ordered]@{ job = $Job; now = $Clock }
        if ($Eta -ne '<none>') { $f.eta = $Eta }
        New-NvConsoleCase 'jobStatus' $Label $f
    }
    # queued: the eta
    $q = New-JsJob 'queued'
    Add-JsCase 'queued, no eta key' $q
    Add-JsCase 'queued, eta null' $q $null
    Add-JsCase 'queued, eta empty' $q ''
    Add-JsCase 'queued, eta a clock time' $q '14:05'
    Add-JsCase 'queued, eta a weekday and time' $q 'Fri 14:05'
    Add-JsCase 'queued, eta a month and day' $q 'Oct 5'
    Add-JsCase 'queued, eta lower case letters still match' $q 'abc 5'
    Add-JsCase 'queued, eta capitals match' $q 'ABC 5'
    Add-JsCase 'queued, eta two letters do not' $q 'Ab 5'
    Add-JsCase 'queued, eta four letters do not' $q 'Frid 5'
    Add-JsCase 'queued, eta three letters and no digit' $q 'Fri soon'
    Add-JsCase 'queued, eta three letters and a double space' $q 'Fri  5'
    Add-JsCase 'queued, eta words' $q 'after #3'
    Add-JsCase 'queued, eta running' $q 'running'
    Add-JsCase 'queued, eta a leading space' $q ' 14:05'
    Add-JsCase 'queued, eta one space' $q ' '
    Add-JsCase 'queued, eta 0' $q '0'
    Add-JsCase 'queued, eta an Arabic-Indic digit first' $q (U '\u0663 min')
    Add-JsCase 'queued, eta Hangul and an astral' $q (U '\ud55c\uae00 \ud83d\ude00')
    Add-JsCase 'queued, eta a digit then Hangul and an astral' $q (U '5\ubd84 \ud83d\ude00')
    Add-JsCase 'queued, eta a letters-and-digit-run' $q 'Mon 9'
    Add-JsCase 'queued, state in capitals' (New-JsJob 'QUEUED') '14:05'
    Add-JsCase 'queued, state mixed' (New-JsJob 'Queued') 'soon'
    # queued: auto-continue
    Add-JsCase 'auto with an eta' (New-JsJob 'queued' ([ordered]@{ auto = $true })) '14:05'
    Add-JsCase 'auto without an eta' (New-JsJob 'queued' ([ordered]@{ auto = $true })) $null
    Add-JsCase 'auto without an eta key' (New-JsJob 'queued' ([ordered]@{ auto = $true }))
    Add-JsCase 'auto with an empty eta' (New-JsJob 'queued' ([ordered]@{ auto = $true })) ''
    Add-JsCase 'auto false' (New-JsJob 'queued' ([ordered]@{ auto = $false })) '14:05'
    Add-JsCase 'auto null' (New-JsJob 'queued' ([ordered]@{ auto = $null })) '14:05'
    Add-JsCase 'auto text' (New-JsJob 'queued' ([ordered]@{ auto = 'yes' })) '14:05'
    Add-JsCase 'auto empty text' (New-JsJob 'queued' ([ordered]@{ auto = '' })) '14:05'
    Add-JsCase 'auto 1' (New-JsJob 'queued' ([ordered]@{ auto = 1 })) '14:05'
    Add-JsCase 'auto 0' (New-JsJob 'queued' ([ordered]@{ auto = 0 })) '14:05'
    Add-JsCase 'auto an object' (New-JsJob 'queued' ([ordered]@{ auto = [ordered]@{ n = 1 } })) 'x'
    Add-JsCase 'auto with a weekday eta' (New-JsJob 'queued' ([ordered]@{ auto = $true })) 'Tue 3:00'
    Add-JsCase 'auto with an eta in Hangul' (New-JsJob 'queued' ([ordered]@{ auto = $true })) (U '\ud55c\uae00')
    # queued: held by the watcher
    $bg = [ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-30T01:30:00Z' }
    Add-JsCase 'deferred: a background command, no start said' (New-JsJob 'queued' $bg) '14:05'
    Add-JsCase 'deferred: a background command since today' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-30T01:30:00Z'; deferSince = '2026-11-30T00:30:00Z' })) '14:05'
    Add-JsCase 'deferred: since yesterday' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-30T01:30:00Z'; deferSince = '2026-11-28T03:20:00Z' })) '14:05'
    Add-JsCase 'deferred: since a week back' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-30T01:30:00Z'; deferSince = '2026-11-20T03:20:00Z' })) '14:05'
    Add-JsCase 'deferred: since with an offset' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-30T10:30:00+09:00'; deferSince = '2026-11-30T09:15:00+09:00' }))
    Add-JsCase 'deferred: since with a fraction' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-30T01:30:00.1234567Z'; deferSince = '2026-11-30T00:30:00.5Z' }))
    Add-JsCase 'deferred: since across the date line to the zone' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-30T01:30:00Z'; deferSince = '2026-11-29T15:30:00Z' }))
    Add-JsCase 'deferred: since null' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-30T01:30:00Z'; deferSince = $null }))
    Add-JsCase 'deferred: since empty' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-30T01:30:00Z'; deferSince = '' }))
    Add-JsCase 'deferred: since not a date' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-30T01:30:00Z'; deferSince = 'a while' }))
    Add-JsCase 'deferred: why in capitals' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'BACKGROUND'; deferUntil = '2026-11-30T01:30:00Z' }))
    Add-JsCase 'deferred: in use' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'in-use'; deferUntil = '2026-11-30T01:30:00Z' })) '14:05'
    Add-JsCase 'deferred: another why says nothing' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'busy'; deferUntil = '2026-11-30T01:30:00Z' })) '14:05'
    Add-JsCase 'deferred: no why says nothing' (New-JsJob 'queued' ([ordered]@{ deferUntil = '2026-11-30T01:30:00Z' })) '14:05'
    Add-JsCase 'deferred: why null' (New-JsJob 'queued' ([ordered]@{ deferWhy = $null; deferUntil = '2026-11-30T01:30:00Z' })) '14:05'
    Add-JsCase 'deferred: the hold is over' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-29T23:30:00Z' })) '14:05'
    Add-JsCase 'deferred: the hold ends this very second' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'background'; deferUntil = '2026-11-30T01:00:00Z' })) '14:05'
    Add-JsCase 'deferred: its chat''s turn' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'turn'; deferUntil = '2026-11-30T01:30:00Z' })) '14:05'
    Add-JsCase 'deferred: its chat''s turn, in capitals' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'TURN'; deferUntil = '2026-11-30T01:30:00Z' })) '14:05'
    Add-JsCase 'deferred: its chat''s turn, the hold over' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'turn'; deferUntil = '2026-11-29T01:30:00Z' })) '14:05'
    Add-JsCase 'deferred: held by another Antigravity session' (New-JsJob 'queued' ([ordered]@{ provider = 'antigravity'; deferWhy = 'antigravity-held'; deferUntil = '2026-11-30T01:30:00Z' })) '14:05'
    Add-JsCase 'deferred: held by another Antigravity session, in capitals' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'ANTIGRAVITY-HELD'; deferUntil = '2026-11-30T01:30:00Z' })) '14:05'
    Add-JsCase 'deferred: the hold ends a second on' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'in-use'; deferUntil = '2026-11-30T01:00:01Z' })) '14:05'
    Add-JsCase 'deferred: no hold time' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'in-use' })) '14:05'
    Add-JsCase 'deferred: hold time null' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'in-use'; deferUntil = $null })) '14:05'
    Add-JsCase 'deferred: hold time empty' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'in-use'; deferUntil = '' })) '14:05'
    Add-JsCase 'deferred: hold time not a date' (New-JsJob 'queued' ([ordered]@{ deferWhy = 'in-use'; deferUntil = 'soon' })) '14:05'
    Add-JsCase 'deferred: outranks auto-continue' (New-JsJob 'queued' ([ordered]@{ auto = $true; deferWhy = 'in-use'; deferUntil = '2026-11-30T01:30:00Z' })) '14:05'
    Add-JsCase 'deferred: auto-continue when the hold is over' (New-JsJob 'queued' ([ordered]@{ auto = $true; deferWhy = 'in-use'; deferUntil = '2026-11-29T01:30:00Z' })) '14:05'
    Add-JsCase 'deferred: a running job is not read as held' (New-JsJob 'running' ([ordered]@{ deferWhy = 'in-use'; deferUntil = '2026-11-30T01:30:00Z'; startedAt = '2026-11-30T00:00:00Z' }))
    # running
    $run = [ordered]@{ startedAt = '2026-11-30T01:05:00Z' }
    function Add-RunCase([string]$Label, $Fields) {
        $j = [ordered]@{ startedAt = '2026-11-30T01:05:00Z' }
        foreach ($k in $Fields.Keys) { $j[$k] = $Fields[$k] }
        Add-JsCase $Label (New-JsJob 'running' $j)
    }
    Add-JsCase 'running since today' (New-JsJob 'running' $run)
    Add-JsCase 'running since yesterday' (New-JsJob 'running' ([ordered]@{ startedAt = '2026-11-28T23:10:00Z' }))
    Add-JsCase 'running since midnight today in the zone' (New-JsJob 'running' ([ordered]@{ startedAt = '2026-11-29T15:00:00Z' }))
    Add-JsCase 'running since a minute before midnight in the zone' (New-JsJob 'running' ([ordered]@{ startedAt = '2026-11-29T14:59:00Z' }))
    Add-JsCase 'running since a week back' (New-JsJob 'running' ([ordered]@{ startedAt = '2026-11-20T01:05:00Z' }))
    Add-JsCase 'running since a time ahead' (New-JsJob 'running' ([ordered]@{ startedAt = '2026-12-02T01:05:00Z' }))
    Add-JsCase 'running since, an offset' (New-JsJob 'running' ([ordered]@{ startedAt = '2026-11-30T09:45:00+09:00' }))
    Add-JsCase 'running since, no start' (New-JsJob 'running')
    Add-JsCase 'running since, a start not a date' (New-JsJob 'running' ([ordered]@{ startedAt = 'yesterday' }))
    Add-JsCase 'running since, an empty start' (New-JsJob 'running' ([ordered]@{ startedAt = '' }))
    Add-JsCase 'RUNNING in capitals' (New-JsJob 'RUNNING' $run)
    Add-RunCase 'a run: Ultracode' ([ordered]@{ ultracode = $true })
    Add-RunCase 'a run: Ultracode false' ([ordered]@{ ultracode = $false })
    Add-RunCase 'a run: effort max' ([ordered]@{ effort = 'max' })
    Add-RunCase 'a run: effort empty' ([ordered]@{ effort = '' })
    Add-RunCase 'a run: effort null' ([ordered]@{ effort = $null })
    Add-RunCase 'a run: Ultracode and effort' ([ordered]@{ ultracode = $true; effort = 'high' })
    Add-RunCase 'a run: claude named, Ultracode' ([ordered]@{ provider = 'claude'; ultracode = $true; effort = 'low' })
    Add-RunCase 'a run: provider null is claude' ([ordered]@{ provider = $null; effort = 'low' })
    Add-RunCase 'a run: claude carries no model' ([ordered]@{ provider = 'claude'; model = 'opus' })
    Add-RunCase 'a run: effort in Hangul and an astral' ([ordered]@{ effort = (U '\ub192\uc74c \ud83d\ude00') })
    Add-RunCase 'a codex run: model and effort' ([ordered]@{ provider = 'codex'; model = 'gpt-5.6'; effortAtQueue = 'medium' })
    Add-RunCase 'a codex run: model only' ([ordered]@{ provider = 'codex'; model = 'gpt-5.6' })
    Add-RunCase 'a codex run: effort only' ([ordered]@{ provider = 'codex'; effortAtQueue = 'medium' })
    Add-RunCase 'a codex run: neither' ([ordered]@{ provider = 'codex' })
    Add-RunCase 'a codex run: a model of the job: none said' ([ordered]@{ provider = 'codex'; model = 'gpt-5.6'; effortAtQueue = 'medium'; runModel = 'gpt-5.7' })
    Add-RunCase 'a codex run: runModel empty' ([ordered]@{ provider = 'codex'; model = 'gpt-5.6'; runModel = '' })
    Add-RunCase 'a codex run: runModel null' ([ordered]@{ provider = 'codex'; model = 'gpt-5.6'; runModel = $null })
    Add-RunCase 'a codex run: Codex in capitals' ([ordered]@{ provider = 'Codex'; model = 'gpt-5.6' })
    Add-RunCase 'a codex run: ignores Ultracode and effort' ([ordered]@{ provider = 'codex'; model = 'm'; ultracode = $true; effort = 'max' })
    Add-RunCase 'a codex run: effort empty' ([ordered]@{ provider = 'codex'; model = 'm'; effortAtQueue = '' })
    Add-RunCase 'a codex run: model in Hangul and an astral' ([ordered]@{ provider = 'codex'; model = (U '\ubaa8\ub378 \ud83d\ude00'); effortAtQueue = 'x' })
    Add-RunCase 'an agy run: a model of the chat' ([ordered]@{ provider = 'antigravity'; model = 'gemini-3.5-pro' })
    Add-RunCase 'an agy run: a model of the job' ([ordered]@{ provider = 'antigravity'; model = 'gemini-3.5-pro'; runModel = 'gemini-3.5-flash' })
    Add-RunCase 'an agy run: runModel empty' ([ordered]@{ provider = 'antigravity'; model = 'gemini-3.5-pro'; runModel = '' })
    Add-RunCase 'an agy run: neither' ([ordered]@{ provider = 'antigravity' })
    Add-RunCase 'an agy run: no effort or Ultracode' ([ordered]@{ provider = 'Antigravity'; model = 'm'; effortAtQueue = 'high'; ultracode = $true; effort = 'max' })
    # needs-input, done, failed, skipped, the rest
    $why = [ordered]@{ reason = 'asked a question' }
    Add-JsCase 'needs-input, a reason' (New-JsJob 'needs-input' ([ordered]@{ result = $why }))
    Add-JsCase 'needs-input, no result' (New-JsJob 'needs-input')
    Add-JsCase 'needs-input, a result with no reason' (New-JsJob 'needs-input' ([ordered]@{ result = [ordered]@{ ok = $false } }))
    Add-JsCase 'needs-input, a reason null' (New-JsJob 'needs-input' ([ordered]@{ result = [ordered]@{ reason = $null } }))
    Add-JsCase 'needs-input, a reason empty' (New-JsJob 'needs-input' ([ordered]@{ result = [ordered]@{ reason = '' } }))
    Add-JsCase 'needs-input, a reason in Hangul and an astral' (New-JsJob 'needs-input' ([ordered]@{ result = [ordered]@{ reason = (U '\uc9c8\ubb38 \ud83d\ude00') } }))
    Add-JsCase 'needs-input, result left out' ([ordered]@{ state = 'needs-input' })
    Add-JsCase 'done, ended today' (New-JsJob 'done' ([ordered]@{ endedAt = '2026-11-30T00:59:00Z' }))
    Add-JsCase 'done, ended days ago' (New-JsJob 'done' ([ordered]@{ endedAt = '2026-11-27T05:00:00Z' }))
    Add-JsCase 'done, ended long ago' (New-JsJob 'done' ([ordered]@{ endedAt = '2026-09-03T05:00:00Z' }))
    Add-JsCase 'done, no end' (New-JsJob 'done')
    Add-JsCase 'done, an end not a date' (New-JsJob 'done' ([ordered]@{ endedAt = 'then' }))
    Add-JsCase 'done, a reason is not said' (New-JsJob 'done' ([ordered]@{ endedAt = '2026-11-30T00:59:00Z'; result = $why }))
    Add-JsCase 'done in capitals' (New-JsJob 'DONE' ([ordered]@{ endedAt = '2026-11-30T00:59:00Z' }))
    Add-JsCase 'failed, a reason' (New-JsJob 'failed' ([ordered]@{ result = [ordered]@{ reason = 'exit 1' } }))
    Add-JsCase 'failed, no reason' (New-JsJob 'failed')
    Add-JsCase 'failed, a reason in Hangul and an astral' (New-JsJob 'failed' ([ordered]@{ result = [ordered]@{ reason = (U '\uc2e4\ud328 \ud83d\ude00') } }))
    Add-JsCase 'skipped, a reason' (New-JsJob 'skipped' ([ordered]@{ result = [ordered]@{ reason = 'chat gone' } }))
    Add-JsCase 'skipped, no reason' (New-JsJob 'skipped')
    Add-JsCase 'Failed mixed case' (New-JsJob 'Failed' ([ordered]@{ result = [ordered]@{ reason = 'x' } }))
    Add-JsCase 'an unknown state' (New-JsJob 'cancelled' ([ordered]@{ result = $why }))
    Add-JsCase 'an unknown state in Hangul and an astral' (New-JsJob (U '\uc911\ub2e8 \ud83d\ude00'))
    Add-JsCase 'state null' (New-JsJob $null)
    Add-JsCase 'state empty' (New-JsJob '')
    Add-JsCase 'state left out' ([ordered]@{ result = $null })
}

function Get-NvConsoleAnswer_jobStatus($In) {
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $a = @{ Job = [pscustomobject]$In.job; Now = [datetime]::ParseExact([string]$In.now, 'yyyy-MM-ddTHH:mm:ss', $inv) }
    if ($In.PSObject.Properties['eta'] -and $null -ne $In.eta) { $a.Eta = [string]$In.eta }
    $r = Use-NvTimeZone 'Korea Standard Time' { Get-ChatConsoleJobStatus @a }
    return [ordered]@{ text = $r.Text; tone = $r.Tone }
}

# --- removeStep: Get-ChatConsoleRemoveStep, Get-ChatConsoleSince ----------------
# input: fn 'step' with since (ms, -1 none) and optional keep; or fn 'since'
# with from and to (tick counts, as a mouse event's Timestamp has them).
# answer: the step's word, or the ms between the ticks across the 2^32 wrap.
function Get-NvConsoleCases_removeStep {
    foreach ($p in @(
            @('none: ask', -1, $null), @('very negative: ask', -100000, $null),
            @('0: double', 0, $null), @('399: double', 399, $null), @('400: remove', 400, $null),
            @('5000: remove', 5000, $null), @('7000 exactly: remove', 7000, $null), @('7001: stale', 7001, $null),
            @('a day: stale', 86400000, $null),
            @('keep 1000, 3000: remove', 3000, 1000), @('keep 1000, 3001: stale', 3001, 1000),
            @('keep 0, 2000: remove', 2000, 0), @('keep 0, 2001: stale', 2001, 0),
            @('keep 5000 given: 7000 remove', 7000, 5000),
            @('keep 100000, 7001: remove', 7001, 100000), @('none with a keep: ask', -1, 1000))) {
        $f = [ordered]@{ fn = 'step'; since = $p[1] }
        if ($null -ne $p[2]) { $f['keep'] = $p[2] }
        New-NvConsoleCase 'removeStep' $p[0] $f
    }
    foreach ($p in @(
            @('same tick', 1000, 1000), @('a later tick', 1000, 1500), @('ticks apart', 0, 2147483647),
            @('across the wrap', 4294967000, 100), @('wrap by one', 4294967295, 0),
            @('a negative tick, as TickCount goes after 24.9 days', -5, 10),
            @('across the signed wrap', 2147483647, -2147483648), @('both negative', -2000, -1000),
            @('one back is a whole turn less one', 5, 4), @('zero to zero', 0, 0))) {
        New-NvConsoleCase 'removeStep' "since $($p[0])" ([ordered]@{ fn = 'since'; from = $p[1]; to = $p[2] })
    }
}

function Get-NvConsoleAnswer_removeStep($In) {
    if ([string]$In.fn -eq 'since') { return [int64](Get-ChatConsoleSince ([int64]$In.from) ([int64]$In.to)) }
    $a = @{ Since = [int64]$In.since }
    if ($In.PSObject.Properties['keep']) { $a['Keep'] = [int64]$In.keep }
    return [string](Get-ChatConsoleRemoveStep @a)
}

# --- askHead: Format-ChatqAskHead, Format-ChatqAskCount -------------------------
# input: ask (null, or count / restart / cause / resetsAt in epoch ms) and now
# (epoch ms). answer: {head, count}. Pinned to UTC and en-US as overlay-panel's
# askHead is: the clock time's weekday is the culture's, and the Rust port
# reads the instant in the zone it is handed. The Rust side is model::ask_head
# and model::ask_count, the ports the panel already uses, pinned here too.
function Get-NvConsoleCases_askHead {
    $now = [DateTimeOffset]::new(2026, 10, 15, 3, 0, 0, [TimeSpan]::Zero).ToUnixTimeMilliseconds()
    $ko = U '\ud55c\uae00'
    $star = U '\ud83d\ude00'
    foreach ($p in @(
            @('no ask at all', $null),
            @('empty ask', [ordered]@{}),
            @('one, the limit, no time', [ordered]@{ count = 1; restart = 0 }),
            @('two, the limit at a time today', [ordered]@{ count = 2; restart = 0; resetsAt = ($now + 7200000) }),
            @('the limit on another day', [ordered]@{ count = 1; restart = 0; resetsAt = ($now + 172800000) }),
            @('the limit, its time passed today', [ordered]@{ count = 1; resetsAt = ($now - 3600000) }),
            @('the limit, yesterday', [ordered]@{ count = 1; resetsAt = ($now - 86400000) }),
            @('midnight is the next day', [ordered]@{ count = 1; resetsAt = ($now + 75600000) }),
            @('a reset of 0 says no time', [ordered]@{ count = 1; resetsAt = 0 }),
            @('a reset of null says no time', [ordered]@{ count = 1; resetsAt = $null }),
            @('restart on every chat, oom', [ordered]@{ count = 2; restart = 2; cause = 'oom' }),
            @('restart on every chat, crash', [ordered]@{ count = 1; restart = 1; cause = 'crash' }),
            @('restart on every chat, no cause', [ordered]@{ count = 1; restart = 1 }),
            @('restart on every chat, a cause not known', [ordered]@{ count = 1; restart = 1; cause = 'reload' }),
            @('restart on every chat, a cause in capitals', [ordered]@{ count = 1; restart = 1; cause = 'CRASH' }),
            @('restart on every chat, Hangul and an astral cause', [ordered]@{ count = 1; restart = 1; cause = "$ko$star" }),
            @('restart on every chat, the limit time ignored', [ordered]@{ count = 2; restart = 2; cause = 'oom'; resetsAt = ($now + 3600000) }),
            @('restart on more than the count', [ordered]@{ count = 1; restart = 5; cause = 'crash' }),
            @('both, a crash', [ordered]@{ count = 3; restart = 1; cause = 'crash'; resetsAt = ($now + 3600000) }),
            @('both, oom, no time', [ordered]@{ count = 3; restart = 2; cause = 'oom' }),
            @('both, no cause, another day', [ordered]@{ count = 2; restart = 1; resetsAt = ($now + 259200000) }),
            @('a negative restart is none', [ordered]@{ count = 2; restart = -1; cause = 'oom' }),
            @('counts as strings', [ordered]@{ count = '2'; restart = '1'; cause = 'OOM' }),
            @('counts with a fraction round to even', [ordered]@{ count = 2.5; restart = 1.5 }),
            @('count 0', [ordered]@{ count = 0; restart = 0 }),
            @('count 0, restart 0 is not both', [ordered]@{ count = 0; restart = 1; cause = 'oom' }),
            @('count 12', [ordered]@{ count = 12; restart = 3; cause = 'oom' }))) {
        New-NvConsoleCase 'askHead' $p[0] ([ordered]@{ ask = $p[1]; now = $now })
    }
}

function Get-NvConsoleAnswer_askHead($In) {
    $now = [int64]$In.now
    return (Use-NvCulture 'en-US' {
            Use-NvTimeZone 'UTC' {
                [ordered]@{
                    head = [string](Format-ChatqAskHead $In.ask ([DateTimeOffset]::FromUnixTimeMilliseconds($now).LocalDateTime))
                    count = [string](Format-ChatqAskCount $In.ask)
                }
            }
        })
}

# --- continueTip: Format-ChatqContinueTip ----------------------------------------
# input: count and restart (the chats, and how many a VS Code restart cut
# off). answer: the Continue / Continue all tooltip.
function Get-NvConsoleCases_continueTip {
    foreach ($p in @(
            @('one, no restart', 1, 0), @('two, no restart', 2, 0), @('none at all', 0, 0),
            @('a negative restart is none', 3, -1), @('a negative count', -1, 0),
            @('one, restarted', 1, 1), @('one, restart beyond', 1, 4),
            @('two, both restarted', 2, 2), @('three, all restarted, past', 3, 9),
            @('three, one restarted', 3, 1), @('two, one restarted', 2, 1),
            @('none, restarted', 0, 1), @('a negative count, restarted', -1, 1),
            @('many', 120, 7))) {
        New-NvConsoleCase 'continueTip' $p[0] ([ordered]@{ count = $p[1]; restart = $p[2] })
    }
}

function Get-NvConsoleAnswer_continueTip($In) {
    return [string](Format-ChatqContinueTip -Count ([int]$In.count) -Restart ([int]$In.restart))
}

# --- leaveTip: Format-ChatqAskLeaveTip -------------------------------------------
# input: ask (null, or count / restart). answer: the Leave button's tooltip.
# The Rust side is model::ask_leave_tip, pinned here too.
function Get-NvConsoleCases_leaveTip {
    foreach ($p in @(
            @('no ask at all', $null), @('empty ask', [ordered]@{}),
            @('the limit only', [ordered]@{ count = 2; restart = 0 }),
            @('no restart key', [ordered]@{ count = 3 }),
            @('a negative restart', [ordered]@{ count = 3; restart = -2 }),
            @('restart on every chat', [ordered]@{ count = 2; restart = 2 }),
            @('restart on one of one', [ordered]@{ count = 1; restart = 1 }),
            @('restart beyond the count', [ordered]@{ count = 1; restart = 6 }),
            @('a restart and no count', [ordered]@{ restart = 1 }),
            @('both', [ordered]@{ count = 3; restart = 1 }),
            @('both, one short of all', [ordered]@{ count = 5; restart = 4; cause = 'oom' }),
            @('counts as strings', [ordered]@{ count = '4'; restart = '2' }),
            @('a fraction rounds to even', [ordered]@{ count = 2.5; restart = 2.5 }))) {
        New-NvConsoleCase 'leaveTip' $p[0] ([ordered]@{ ask = $p[1] })
    }
}

function Get-NvConsoleAnswer_leaveTip($In) {
    return [string](Format-ChatqAskLeaveTip $In.ask)
}

# --- continueSay: Format-ChatqContinueSay ----------------------------------------
# input: queued, had (counts) and restart (bool: every one was cut off by a
# restart), and slots (the N the watcher runs with, 1 where the case has none).
# answer: what a Continue says it did. A count below 1 queues none, and any had
# but 0 is said (a negative one too: PowerShell reads it as true).
function Get-NvConsoleCases_continueSay {
    foreach ($q in @(0, 1, 2, 5, -1)) {
        foreach ($h in @(0, 1, 3, -2)) {
            foreach ($r in @($false, $true)) {
                New-NvConsoleCase 'continueSay' "queued $q, had $h, restart $r" ([ordered]@{ queued = $q; had = $h; restart = $r })
            }
        }
    }
    New-NvConsoleCase 'continueSay' 'many' ([ordered]@{ queued = 120; had = 45; restart = $false })
    # N jobs side by side: the continues are one per chat, so k at once or k at a time
    foreach ($s in @(1, 3, 8)) {
        foreach ($q in @(0, 1, 2, 3, 5, 9)) {
            foreach ($r in @($false, $true)) {
                New-NvConsoleCase 'continueSay' "slots $s, queued $q, restart $r" ([ordered]@{ queued = $q; had = 1; restart = $r; slots = $s })
            }
        }
    }
}

function Get-NvConsoleAnswer_continueSay($In) {
    $slots = if ($In.PSObject.Properties['slots']) { [int]$In.slots } else { 1 }
    return [string](Format-ChatqContinueSay -Queued ([int]$In.queued) -Had ([int]$In.had) -Restart:([bool]$In.restart) -Slots $slots)
}

# --- autoNote: Format-ChatqAutoJobNote (the part of Get-ChatqAutoJobNote after it read the marker) ---
# input: marker (null for none, else the marker's fields: why, cutAt, resetsAt,
# any other) and now (local, "yyyy-MM-ddTHH:mm:ss"). answer: the console's
# detail line for an auto job. Zone pinned to Korea Standard Time (no DST) and
# the clock to now: a stamp shows as HH:mm on now's day, 'ddd HH:mm' (invariant)
# on another. Stamps all end Z or an offset, as the queue writes them: one with
# neither reads as UTC on 5.1 and is kept as it is on Core, so it is no case.
function Get-NvConsoleCases_autoNote {
    $now = '2026-11-30T10:00:00'
    function Add-AnCase([string]$Label, $Marker) {
        New-NvConsoleCase 'autoNote' $Label ([ordered]@{ marker = $Marker; now = $now })
    }
    Add-AnCase 'no marker' $null
    Add-AnCase 'an empty marker' ([ordered]@{})
    Add-AnCase 'a marker with neither stamp' ([ordered]@{ jobId = 'abc'; why = 'limit' })
    Add-AnCase 'cut off today' ([ordered]@{ cutAt = '2026-11-30T00:30:00Z' })
    Add-AnCase 'cut off on another day' ([ordered]@{ cutAt = '2026-11-29T10:00:00Z' })
    Add-AnCase 'reset today' ([ordered]@{ resetsAt = '2026-11-30T05:00:00Z' })
    Add-AnCase 'reset another day' ([ordered]@{ resetsAt = '2026-12-01T05:00:00Z' })
    Add-AnCase 'cut off and reset, both today' ([ordered]@{ cutAt = '2026-11-30T00:30:00Z'; resetsAt = '2026-11-30T04:00:00Z' })
    Add-AnCase 'cut off today, reset tomorrow' ([ordered]@{ cutAt = '2026-11-30T00:30:00Z'; resetsAt = '2026-12-01T03:00:00Z' })
    Add-AnCase 'cut off yesterday, reset today' ([ordered]@{ cutAt = '2026-11-29T05:00:00Z'; resetsAt = '2026-11-30T03:00:00Z' })
    Add-AnCase 'the local midnight, today' ([ordered]@{ cutAt = '2026-11-29T15:00:00Z' })
    Add-AnCase 'one second before the local midnight, yesterday' ([ordered]@{ cutAt = '2026-11-29T14:59:59Z' })
    Add-AnCase 'the last second of the local day' ([ordered]@{ cutAt = '2026-11-30T14:59:59Z' })
    Add-AnCase 'the first second of the next local day' ([ordered]@{ cutAt = '2026-11-30T15:00:00Z' })
    Add-AnCase 'a year ago, the same weekday and date' ([ordered]@{ cutAt = '2025-11-30T01:00:00Z' })
    Add-AnCase 'an offset, same instant as today' ([ordered]@{ cutAt = '2026-11-30T09:00:00+09:00' })
    Add-AnCase 'an offset behind, into the next local day' ([ordered]@{ cutAt = '2026-11-30T09:00:00-05:00' })
    Add-AnCase 'an offset ahead, into the day before' ([ordered]@{ resetsAt = '2026-11-30T00:30:00+09:00' })
    Add-AnCase 'fractional seconds' ([ordered]@{ cutAt = '2026-11-30T00:30:00.9876543Z'; resetsAt = '2026-11-30T05:59:59.5Z' })
    Add-AnCase 'a stamp that is not a date is none' ([ordered]@{ cutAt = 'soon' })
    Add-AnCase 'a bad cut off, a good reset' ([ordered]@{ cutAt = 'soon'; resetsAt = '2026-11-30T05:00:00Z' })
    Add-AnCase 'empty stamps' ([ordered]@{ cutAt = ''; resetsAt = '' })
    Add-AnCase 'null stamps' ([ordered]@{ cutAt = $null; resetsAt = $null })
    Add-AnCase 'overloaded, no stamp' ([ordered]@{ why = 'overloaded' })
    Add-AnCase 'overloaded, cut off today' ([ordered]@{ why = 'overloaded'; cutAt = '2026-11-30T00:30:00Z' })
    Add-AnCase 'overloaded, cut off another day' ([ordered]@{ why = 'overloaded'; cutAt = '2026-11-28T10:00:00Z' })
    Add-AnCase 'overloaded, a reset is not said' ([ordered]@{ why = 'overloaded'; resetsAt = '2026-12-01T05:00:00Z' })
    Add-AnCase 'overloaded, a bad cut off' ([ordered]@{ why = 'overloaded'; cutAt = 'soon' })
    Add-AnCase 'overloaded in capitals' ([ordered]@{ why = 'OVERLOADED'; cutAt = '2026-11-30T00:30:00Z' })
    Add-AnCase 'overloaded with a space is the limit' ([ordered]@{ why = 'overloaded '; cutAt = '2026-11-30T00:30:00Z' })
    Add-AnCase 'another why is the limit' ([ordered]@{ why = 'limit'; cutAt = '2026-11-30T00:30:00Z'; resetsAt = '2026-11-30T04:00:00Z' })
    Add-AnCase 'a why that is empty' ([ordered]@{ why = ''; resetsAt = '2026-11-30T04:00:00Z' })
    Add-AnCase 'a why that is null' ([ordered]@{ why = $null; resetsAt = '2026-11-30T04:00:00Z' })
    Add-AnCase 'a why in Hangul' ([ordered]@{ why = (U '\uacfc\ubd80\ud558'); cutAt = '2026-11-30T00:30:00Z' })
    Add-AnCase 'a why with an astral character' ([ordered]@{ why = (U '\ud83d\ude00'); cutAt = '2026-11-30T00:30:00Z' })
    Add-AnCase 'a why that is a number' ([ordered]@{ why = 5; cutAt = '2026-11-30T00:30:00Z' })
}

function Get-NvConsoleAnswer_autoNote($In) {
    $at = "$([string]$In.now)+09:00"
    return (Use-NvTimeZone 'Korea Standard Time' { Use-NvClock $at { Format-ChatqAutoJobNote $In.marker } })
}

# --- watcher: Get-ChatConsoleWatchWord ---------------------------------------------
# input: requesting, watcher, queued (the three truths Update-ChatConsoleWatcher
# gathers). answer: the word.
function Get-NvConsoleCases_watcher {
    foreach ($r in $false, $true) {
        foreach ($w in $false, $true) {
            foreach ($q in $false, $true) {
                New-NvConsoleCase 'watcher' "requesting $r, watcher $w, queued $q" ([ordered]@{ requesting = $r; watcher = $w; queued = $q })
            }
        }
    }
}

function Get-NvConsoleAnswer_watcher($In) {
    return [string](Get-ChatConsoleWatchWord -Requesting ([bool]$In.requesting) -Watcher ([bool]$In.watcher) -Queued ([bool]$In.queued))
}

# --- header: Get-ChatConsoleHeaderText -----------------------------------------------
# input: usage (null or a list of {provider, windows: [{label, percent}]}; an
# entry may be null, windows null or left out) and counts (null, or {queued,
# running, [cutOff]}). answer: the header's line, its parts joined by the middle
# dot. [int] rounds half to even; a percent is said as PowerShell puts a number
# in a string.
function Get-NvConsoleCases_header {
    function New-HdWin($Label, $Percent) { return [ordered]@{ label = $Label; percent = $Percent } }
    function Add-HdCase([string]$Label, $Usage, $Counts) {
        New-NvConsoleCase 'header' $Label ([ordered]@{ usage = $Usage; counts = $Counts })
    }
    $claude = [ordered]@{ provider = 'Claude'; windows = @((New-HdWin '5h' 42), (New-HdWin '7d' 13)) }
    $codex = [ordered]@{ provider = 'Codex'; windows = @((New-HdWin '5h' 7), (New-HdWin 'week' 100)) }
    Add-HdCase 'nothing at all' $null $null
    Add-HdCase 'no usage, no counts' @() $null
    Add-HdCase 'one provider, two windows' @($claude) $null
    Add-HdCase 'two providers' @($claude, $codex) $null
    Add-HdCase 'a provider with no windows' @([ordered]@{ provider = 'Codex'; windows = @() }) $null
    Add-HdCase 'a provider whose windows are null' @([ordered]@{ provider = 'Codex'; windows = $null }) $null
    Add-HdCase 'a provider with no windows key' @([ordered]@{ provider = 'Codex' }) $null
    Add-HdCase 'a null entry is skipped' @($null, $claude) $null
    Add-HdCase 'a null window' @([ordered]@{ provider = 'Claude'; windows = @($null, (New-HdWin '7d' 5)) }) $null
    Add-HdCase 'a provider with no name' @([ordered]@{ windows = @((New-HdWin '5h' 3)) }) $null
    Add-HdCase 'percent fraction, zero and null' @([ordered]@{ provider = 'Claude'; windows = @((New-HdWin '5h' 55.5), (New-HdWin '7d' 0), (New-HdWin 'opus' $null)) }) $null
    Add-HdCase 'percent as text' @([ordered]@{ provider = 'Claude'; windows = @((New-HdWin '5h' '7'), (New-HdWin '7d' 'high')) }) $null
    Add-HdCase 'label none' @([ordered]@{ provider = 'Claude'; windows = @((New-HdWin $null 9)) }) $null
    Add-HdCase 'Hangul and astral words' @([ordered]@{ provider = (U '\ud55c\uae00 \ud83d\ude00'); windows = @((New-HdWin (U '\ub77c\ubca8 \ud83d\ude00') 20), (New-HdWin 'x' 1)) }) $null
    Add-HdCase 'a lone usage object, not a list' $claude $null
    Add-HdCase 'queued only' $null ([ordered]@{ queued = 2; running = 0 })
    Add-HdCase 'running only' $null ([ordered]@{ queued = 0; running = 1 })
    Add-HdCase 'queued and running' $null ([ordered]@{ queued = 3; running = 1 })
    Add-HdCase 'all three' $null ([ordered]@{ queued = 1; running = 2; cutOff = 3 })
    Add-HdCase 'cut off only' $null ([ordered]@{ queued = 0; running = 0; cutOff = 4 })
    Add-HdCase 'cut off 0' $null ([ordered]@{ queued = 0; running = 0; cutOff = 0 })
    Add-HdCase 'cut off null' $null ([ordered]@{ queued = 1; running = 0; cutOff = $null })
    Add-HdCase 'all zero' $null ([ordered]@{ queued = 0; running = 0 })
    Add-HdCase 'counts as text' $null ([ordered]@{ queued = '3'; running = '1'; cutOff = '2' })
    Add-HdCase 'counts with a fraction round to even' $null ([ordered]@{ queued = 2.5; running = 3.5; cutOff = 0.5 })
    Add-HdCase 'counts negative' $null ([ordered]@{ queued = -1; running = 0 })
    Add-HdCase 'counts null' $null ([ordered]@{ queued = $null; running = $null })
    Add-HdCase 'counts empty object' $null ([ordered]@{})
    Add-HdCase 'usage and counts' @($claude) ([ordered]@{ queued = 1; running = 1 })
    Add-HdCase 'two providers and all counts' @($claude, $codex) ([ordered]@{ queued = 2; running = 1; cutOff = 5 })
    Add-HdCase 'a provider with no windows, then counts' @([ordered]@{ provider = 'Codex'; windows = @() }) ([ordered]@{ queued = 1; running = 0 })
}

function Get-NvConsoleAnswer_header($In) {
    return [string](Get-ChatConsoleHeaderText -Usage $In.usage -Counts $In.counts)
}

# --- block: Get-ChatConsoleBlockFrom (what Get-ChatConsoleBlock reads) ------------
# input: blocks (null, or {key: {until, type, source}}, until epoch ms or null),
# usage (a list of {provider, windows: [{label, limited, resetsAt (ms)}]}),
# cutOff (a list of {why, resetsAt (ms or null)}; an entry may be null),
# provider (null for none) and now (epoch ms). answer: null, or {until, type,
# [why]} with until as "yyyy-MM-ddTHH:mm:ss.fff": only the watcher's block has
# a why. Pinned to UTC, as askHead is: the function reads epoch ms into local
# times. A hashtable's keys come in no fixed order, so no case has two keys that
# both match the provider and both hold an until. -like with a provider that has
# a wildcard in it is not a case: the providers are claude, codex and antigravity.
function Get-NvConsoleCases_block {
    $now = [DateTimeOffset]::new(2026, 11, 30, 10, 0, 0, [TimeSpan]::Zero).ToUnixTimeMilliseconds()
    $hour = 3600000
    $later = $now + 2 * $hour
    $soon = $now + 30 * 60000
    $past = $now - $hour
    function New-BkBlock($Until, $Type, $Source) { return [ordered]@{ until = $Until; type = $Type; source = $Source } }
    function New-BkWin($Label, $Limited, $ResetsAt) { return [ordered]@{ label = $Label; limited = $Limited; resetsAt = $ResetsAt } }
    function New-BkUse($Provider, $Windows) { return [ordered]@{ provider = $Provider; windows = $Windows } }
    function New-BkCut($Why, $ResetsAt) { return [ordered]@{ why = $Why; resetsAt = $ResetsAt } }
    function Add-BkCase([string]$Label, $Blocks, $Usage, $CutOff, $Provider) {
        New-NvConsoleCase 'block' $Label ([ordered]@{ blocks = $Blocks; usage = $Usage; cutOff = $CutOff; provider = $Provider; now = $now })
    }
    $cl5 = New-BkUse 'Claude' @((New-BkWin '5h' $true $later))
    $cx5 = New-BkUse 'Codex' @((New-BkWin 'week' $true $later))
    $ag5 = New-BkUse 'Antigravity' @((New-BkWin 'week' $true $later))
    # the watcher's blocks
    Add-BkCase 'nothing known' $null @() @() 'claude'
    Add-BkCase 'empty blocks, nothing else' ([ordered]@{}) @() @() 'claude'
    Add-BkCase 'the watcher blocks claude' ([ordered]@{ claude = (New-BkBlock $later 'overloaded' 'HTTP 529') }) @() @() 'claude'
    Add-BkCase 'the key of a profile: claude|work' ([ordered]@{ 'claude|work' = (New-BkBlock $later 'limit' 'x') }) @() @() 'claude'
    Add-BkCase 'the key of an empty profile: claude|' ([ordered]@{ 'claude|' = (New-BkBlock $later 'limit' 'x') }) @() @() 'claude'
    Add-BkCase 'claudex is another provider' ([ordered]@{ claudex = (New-BkBlock $later 'limit' 'x') }) @() @() 'claude'
    Add-BkCase 'a codex block, asked for claude' ([ordered]@{ codex = (New-BkBlock $later 'limit' 'x') }) @() @() 'claude'
    Add-BkCase 'a codex block, asked for codex' ([ordered]@{ codex = (New-BkBlock $later 'limit' 'x'); claude = (New-BkBlock $soon 'overloaded' 'y') }) @() @() 'codex'
    Add-BkCase 'the key in capitals, the provider not' ([ordered]@{ CLAUDE = (New-BkBlock $later 'limit' 'x') }) @() @() 'claude'
    Add-BkCase 'the provider in capitals, the key not' ([ordered]@{ claude = (New-BkBlock $later 'limit' 'x') }) @() @() 'CLAUDE'
    Add-BkCase 'a profile key, the provider in capitals' ([ordered]@{ 'claude|a' = (New-BkBlock $later 'limit' 'x') }) @() @() 'Claude'
    Add-BkCase 'a block with no until is skipped' ([ordered]@{ claude = (New-BkBlock $null 'limit' 'x') }) @() @() 'claude'
    Add-BkCase 'a block with no until, the window next' ([ordered]@{ claude = (New-BkBlock $null 'limit' 'x') }) @($cl5) @() 'claude'
    Add-BkCase 'a block already over is still the block' ([ordered]@{ claude = (New-BkBlock $past 'limit' 'x') }) @($cl5) @() 'claude'
    Add-BkCase 'a refused login says why' ([ordered]@{ claude = (New-BkBlock $later 'login needed' 'login refused: OAuth token has expired. (401)') }) @() @() 'claude'
    Add-BkCase 'type and source none' ([ordered]@{ claude = (New-BkBlock $later $null $null) }) @() @() 'claude'
    Add-BkCase 'Hangul and astral type and source' ([ordered]@{ claude = (New-BkBlock $later (U '\uc885\ub958 \ud83d\ude00') (U '\uc774\uc720 \ud83d\ude00')) }) @() @() 'claude'
    Add-BkCase 'no provider is claude' ([ordered]@{ claude = (New-BkBlock $later 'limit' 'x') }) @() @() $null
    Add-BkCase 'an empty provider is claude' ([ordered]@{ claude = (New-BkBlock $later 'limit' 'x') }) @() @() ''
    Add-BkCase 'another provider has its own key only' ([ordered]@{ claude = (New-BkBlock $later 'limit' 'x'); other = (New-BkBlock $soon 'limit' 'o') }) @() @() 'other'
    Add-BkCase 'the block outranks a window and a cut-off chat' ([ordered]@{ claude = (New-BkBlock $soon 'overloaded' 'x') }) @($cl5) @((New-BkCut 'limit' $later)) 'claude'
    # the usage windows
    Add-BkCase 'a limited window ahead' $null @($cl5) @() 'claude'
    Add-BkCase 'a limited window already reset' $null @((New-BkUse 'Claude' @((New-BkWin '5h' $true $past)))) @() 'claude'
    Add-BkCase 'a window that resets this very instant' $null @((New-BkUse 'Claude' @((New-BkWin '5h' $true $now)))) @() 'claude'
    Add-BkCase 'a window one millisecond ahead' $null @((New-BkUse 'Claude' @((New-BkWin '5h' $true ($now + 1))))) @() 'claude'
    Add-BkCase 'a window not limited' $null @((New-BkUse 'Claude' @((New-BkWin '5h' $false $later)))) @() 'claude'
    Add-BkCase 'a limited window with no reset' $null @((New-BkUse 'Claude' @((New-BkWin '5h' $true $null)))) @() 'claude'
    Add-BkCase 'a limited window with reset 0' $null @((New-BkUse 'Claude' @((New-BkWin '5h' $true 0)))) @() 'claude'
    Add-BkCase 'the first window that qualifies wins' $null @((New-BkUse 'Claude' @((New-BkWin '5h' $false $later), (New-BkWin '7d' $true $soon), (New-BkWin 'opus' $true $later)))) @() 'claude'
    Add-BkCase 'a null window is skipped' $null @((New-BkUse 'Claude' @($null, (New-BkWin '7d' $true $later)))) @() 'claude'
    Add-BkCase 'a window whose label is Hangul and astral' $null @((New-BkUse 'Claude' @((New-BkWin (U '\uc8fc\uac04 \ud83d\ude00') $true $later)))) @() 'claude'
    Add-BkCase 'a window with no label' $null @((New-BkUse 'Claude' @((New-BkWin $null $true $later)))) @() 'claude'
    Add-BkCase 'codex reads the Codex usage' $null @($cl5, $cx5) @() 'codex'
    Add-BkCase 'codex in capitals reads the Codex usage' $null @($cl5, $cx5) @() 'CODEX'
    Add-BkCase 'claude does not read the Codex usage' $null @($cx5) @() 'claude'
    Add-BkCase 'antigravity reads its own window' $null @($cl5, $ag5) @() 'antigravity'
    Add-BkCase 'antigravity in capitals reads its own window' $null @($cl5, $ag5) @() 'ANTIGRAVITY'
    Add-BkCase 'antigravity does not read the Claude usage' $null @($cl5, $cx5) @() 'antigravity'
    Add-BkCase 'claude does not read the Antigravity usage' $null @($ag5) @() 'claude'
    Add-BkCase 'an antigravity block of the watcher' ([ordered]@{ antigravity = (New-BkBlock $later 'weekly' 'usage') }) @($cl5) @() 'antigravity'
    Add-BkCase 'the usage provider in lower case' $null @((New-BkUse 'claude' @((New-BkWin '5h' $true $later)))) @() 'claude'
    Add-BkCase 'two usages of one provider: the first only' $null @((New-BkUse 'Claude' @((New-BkWin '5h' $false $later))), (New-BkUse 'Claude' @((New-BkWin '7d' $true $later)))) @() 'claude'
    Add-BkCase 'a null usage entry' $null @($null, $cl5) @() 'claude'
    Add-BkCase 'a usage with no windows' $null @((New-BkUse 'Claude' @())) @() 'claude'
    Add-BkCase 'a usage whose windows are null' $null @((New-BkUse 'Claude' $null)) @() 'claude'
    Add-BkCase 'no usage at all' $null $null @() 'claude'
    Add-BkCase 'another provider reads the Claude usage' $null @($cl5) @() 'other'
    Add-BkCase 'the window outranks a cut-off chat' $null @((New-BkUse 'Claude' @((New-BkWin '5h' $true $soon)))) @((New-BkCut 'limit' $later)) 'claude'
    # the chats the limit cut off
    Add-BkCase 'a chat cut off by the limit' $null @() @((New-BkCut 'limit' $later)) 'claude'
    Add-BkCase 'the latest reset of several' $null @() @((New-BkCut 'limit' $soon), (New-BkCut 'limit' $later), (New-BkCut 'limit' ($now + $hour))) 'claude'
    Add-BkCase 'a reset already past is ignored' $null @() @((New-BkCut 'limit' $past), (New-BkCut 'limit' $soon)) 'claude'
    Add-BkCase 'a reset this very instant is ignored' $null @() @((New-BkCut 'limit' $now)) 'claude'
    Add-BkCase 'a reset one millisecond ahead' $null @() @((New-BkCut 'limit' ($now + 1))) 'claude'
    Add-BkCase 'a chat cut off by a 529 is no limit' $null @() @((New-BkCut 'overloaded' $later)) 'claude'
    Add-BkCase 'a chat cut off by a restart is no limit' $null @() @((New-BkCut 'restart' $later)) 'claude'
    Add-BkCase 'why in capitals' $null @() @((New-BkCut 'LIMIT' $later)) 'claude'
    Add-BkCase 'a cut-off chat with no reset' $null @() @((New-BkCut 'limit' $null)) 'claude'
    Add-BkCase 'a null cut-off entry' $null @() @($null, (New-BkCut 'limit' $soon)) 'claude'
    Add-BkCase 'only the later of two is the limit, the other a 529' $null @() @((New-BkCut 'overloaded' $later), (New-BkCut 'limit' $soon)) 'claude'
    Add-BkCase 'codex ignores the cut-off chats' $null @() @((New-BkCut 'limit' $later)) 'codex'
    Add-BkCase 'another provider ignores the cut-off chats' $null @() @((New-BkCut 'limit' $later)) 'other'
    Add-BkCase 'antigravity ignores the cut-off chats' $null @() @((New-BkCut 'limit' $later)) 'antigravity'
    Add-BkCase 'no cut-off list' $null @() $null 'claude'
}

function Get-NvConsoleAnswer_block($In) {
    $r = Use-NvTimeZone 'UTC' {
        $inv = [System.Globalization.CultureInfo]::InvariantCulture
        $at = { param($ms) if ($null -eq $ms) { $null } else { [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$ms).LocalDateTime } }
        $b = $null
        if ($null -ne $In.blocks) {
            $b = @{}
            foreach ($p in $In.blocks.PSObject.Properties) {
                $b[$p.Name] = [pscustomobject]@{ Until = (& $at $p.Value.until); Type = $p.Value.type; Source = $p.Value.source }
            }
        }
        $cut = @(foreach ($c in @($In.cutOff)) { if ($null -eq $c) { $null } else { [pscustomobject]@{ Why = $c.why; ResetsAt = (& $at $c.resetsAt) } } })
        $block = Get-ChatConsoleBlockFrom -Blocks $b -Usage $In.usage -CutOff $cut -Provider $In.provider -Now (& $at ([int64]$In.now))
        if ($null -eq $block) { return $null }
        $o = [ordered]@{ until = $block.Until.ToString('yyyy-MM-ddTHH:mm:ss.fff', $inv); type = [string]$block.Type }
        if ($block.PSObject.Properties['Why']) { $o.why = [string]$block.Why }
        $o
    }
    return $r
}

# --- chatItems: Get-ChatConsoleChatList (what Get-ChatConsoleChatItems reads) -----
# input: rows (the snapshot's rows, as {kind, sessionId, status, title, project,
# cwd, stateText, chat, [path]}; an entry may be null), askItems (the reset ask's
# chats: {id, cwd, title, at, why, cause, resetsAt, path}, times epoch ms),
# rowsOff (overlay.cutOff is false), pool (the index's chats, newest first: {id,
# provider, title, path, ageSecs}, ageSecs null for none), search and text ({session
# id: path}, the collector's per-chat text) and now (epoch ms). answer: {cutOff,
# open, recent}, each a list of {key, kind, provider, id, title, project, cwd,
# path, state, status, live, row}: row is the text "snapshot" where the item
# carries the snapshot's own row, else the row made for it, field by field; or
# {throws: true} where the function stops (an ask chat whose cwd is only slashes).
# Pinned to UTC and the clock to now, as the cut-off words say clock times; Get-ChatAge
# reads [DateTime]::Now itself and cannot be given a clock, so a pool entry
# is an age the answer turns into a time, 5 s either side of each threshold of
# its words (60 s, 1 h, 1 d, 30 d, 365 d), and no time goes in the answer.
# Not a case: a title cut inside an astral character (a lone surrogate, which
# serde_json refuses), a session id that differs from another only in a letter
# that is not ASCII (hashtable keys fold case by the culture), and a cwd that is
# a bare drive ('C:', once its trailing slash goes) or a share's root: Split-Path
# -Leaf reads that drive's current folder, and 5.1 and Core split a UNC root
# differently.
function Get-NvConsoleCases_chatItems {
    $now = [DateTimeOffset]::new(2026, 11, 30, 10, 0, 0, [TimeSpan]::Zero).ToUnixTimeMilliseconds()
    $hour = 3600000
    $ko = U '\ud55c\uae00'
    $star = U '\ud83d\ude00'
    function New-CiRow($Kind, $Id, $Status, $Title, $Project, $Cwd, $StateText, $Chat, $Path = '<none>') {
        $r = [ordered]@{ kind = $Kind; sessionId = $Id; status = $Status; title = $Title; project = $Project; cwd = $Cwd; stateText = $StateText; chat = $Chat }
        if ($Path -ne '<none>') { $r.path = $Path }
        return $r
    }
    function New-CiAsk($Id, $Why, $Cwd, $Title, $At, $ResetsAt, $Cause = $null, $Path = $null) {
        return [ordered]@{ id = $Id; cwd = $Cwd; title = $Title; at = $At; why = $Why; cause = $Cause; resetsAt = $ResetsAt; path = $Path }
    }
    function New-CiPool($Id, $Provider, $Title, $Path, $Age) {
        return [ordered]@{ id = $Id; provider = $Provider; title = $Title; path = $Path; ageSecs = $Age }
    }
    function Add-CiCase([string]$Label, $Rows, $Ask, [bool]$RowsOff, $Pool, $Search, $Text = $null) {
        New-NvConsoleCase 'chatItems' $Label ([ordered]@{ rows = $Rows; askItems = $Ask; rowsOff = $RowsOff; pool = $Pool; search = $Search; text = $(if ($null -ne $Text) { $Text } else { [ordered]@{} }); now = $now })
    }
    $open1 = New-CiRow 'session' 'aaa-1' 'idle' 'Fix the parser' 'chatq' 'C:\work\chatq' 'idle 3m' 'idle'
    $open2 = New-CiRow 'session' 'aaa-2' 'busy' 'Write docs' 'docs' 'C:\work\docs' 'working' 'busy'
    $cut1 = New-CiRow 'cutoff' 'ccc-1' 'cutoff' 'Cut by the limit' 'chatq' 'C:\work\chatq' 'cut off - resets 12:00' $null
    $none = @()
    # the snapshot's rows
    Add-CiCase 'nothing at all' $none $none $false $none $null
    Add-CiCase 'an open chat' @($open1) $none $false $none $null
    Add-CiCase 'two open chats keep their order' @($open2, $open1) $none $false $none $null
    Add-CiCase 'a cut-off row' @($cut1) $none $false $none $null
    Add-CiCase 'a session row with status cutoff is cut off, live kept' @((New-CiRow 'session' 'sss-1' 'cutoff' 'A chat' 'p' 'C:\p' 'cut off' 'cutoff')) $none $false $none $null
    Add-CiCase 'a cutoff row with another status is open, live none' @((New-CiRow 'cutoff' 'ccc-2' 'idle' 'A chat' 'p' 'C:\p' 'back' 'idle')) $none $false $none $null
    Add-CiCase 'kind and status in capitals' @((New-CiRow 'Session' 'ddd-1' 'CutOff' 'A chat' 'p' 'C:\p' 'x' 'idle'), (New-CiRow 'CUTOFF' 'ddd-2' 'Cutoff' 'B chat' 'p' 'C:\p' 'y' 'x')) $none $false $none $null
    Add-CiCase 'other kinds are not chats' @((New-CiRow 'job' 'eee-1' 'idle' 'Job' 'p' 'C:\p' 'x' 'idle'), (New-CiRow 'recent' 'eee-2' 'recent' 'R' 'p' 'C:\p' 'x' 'idle'), (New-CiRow $null 'eee-3' 'idle' 'N' 'p' 'C:\p' 'x' 'idle'), $open1) $none $false $none $null
    Add-CiCase 'a null row is skipped' @($null, $open1) $none $false $none $null
    Add-CiCase 'a row with no session id is skipped' @((New-CiRow 'session' $null 'idle' 'A' 'p' 'C:\p' 'x' 'idle'), (New-CiRow 'session' '' 'idle' 'B' 'p' 'C:\p' 'x' 'idle'), $open1) $none $false $none $null
    Add-CiCase 'a session chat none says empty, not none' @((New-CiRow 'session' 'fff-1' 'idle' 'A' 'p' 'C:\p' 'x' $null)) $none $false $none $null
    Add-CiCase 'the same chat twice is listed twice' @($open1, $open1) $none $false $none $null
    Add-CiCase 'title, project and cwd none say empty' @((New-CiRow 'session' 'ggg-1' 'idle' $null $null $null $null 'idle')) $none $false $none $null
    Add-CiCase 'Hangul and astral words' @((New-CiRow 'session' 'hhh-1' 'idle' "$ko $star" (U '\ud504\ub85c\uc81d\ud2b8 \ud83d\ude00') (U 'C:\\\ud55c\uae00\\\ud83d\ude00') (U '\uc720\ud734 \ud83d\ude00') 'idle')) $none $false $none $null
    Add-CiCase 'cut off, open and cut off again: sections apart, order kept' @($cut1, $open1, (New-CiRow 'session' 'ccc-3' 'cutoff' 'Second cut' 'p' 'C:\p' 'x' 'idle'), $open2) $none $false $none $null
    # the path of a row
    Add-CiCase 'a row with a path keeps it' @((New-CiRow 'session' 'ppp-1' 'idle' 'A' 'p' 'C:\p' 'x' 'idle' 'C:\x\a.jsonl')) $none $false $none $null ([ordered]@{ 'ppp-1' = 'C:\text\a.jsonl' })
    Add-CiCase 'an empty path falls back to the text' @((New-CiRow 'session' 'ppp-1' 'idle' 'A' 'p' 'C:\p' 'x' 'idle' '')) $none $false $none $null ([ordered]@{ 'ppp-1' = 'C:\text\a.jsonl' })
    Add-CiCase 'a null path falls back to the text' @((New-CiRow 'session' 'ppp-1' 'idle' 'A' 'p' 'C:\p' 'x' 'idle' $null)) $none $false $none $null ([ordered]@{ 'ppp-1' = 'C:\text\a.jsonl' })
    Add-CiCase 'no path key falls back to the text' @((New-CiRow 'session' 'ppp-1' 'idle' 'A' 'p' 'C:\p' 'x' 'idle')) $none $false $none $null ([ordered]@{ 'ppp-1' = 'C:\text\a.jsonl' })
    Add-CiCase 'the text found by an id in other case' @((New-CiRow 'session' 'PPP-1' 'idle' 'A' 'p' 'C:\p' 'x' 'idle')) $none $false $none $null ([ordered]@{ 'ppp-1' = 'C:\text\a.jsonl' })
    Add-CiCase 'no path, no text: none' @($open1) $none $false $none $null
    Add-CiCase 'text with a path none says empty' @($open1) $none $false $none $null ([ordered]@{ 'aaa-1' = $null })
    Add-CiCase 'the text of another chat' @($open1) $none $false $none $null ([ordered]@{ 'zzz' = 'C:\z.jsonl' })
    # the reset ask's chats
    $at1 = $now - 3 * $hour
    $ask1 = New-CiAsk 'ask-1' 'limit' 'C:\work\proj' 'Ask chat one' $at1 ($now + 2 * $hour) $null 'C:\ask\1.jsonl'
    Add-CiCase 'rows on: the ask is not read' $none @($ask1) $false $none $null
    Add-CiCase 'rows off: the ask is read' $none @($ask1) $true $none $null
    Add-CiCase 'rows off, no ask items' $none $none $true $none $null
    Add-CiCase 'a reset another day says the weekday' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' 'T' $at1 ($now + 23 * $hour))) $true $none $null
    Add-CiCase 'a reset that has passed' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' 'T' $at1 ($now - $hour))) $true $none $null
    Add-CiCase 'a reset this very instant' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' 'T' $at1 $now)) $true $none $null
    Add-CiCase 'no reset' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' 'T' $at1 $null)) $true $none $null
    Add-CiCase 'a reset of 0' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' 'T' $at1 0)) $true $none $null
    Add-CiCase 'no why is the limit' $none @((New-CiAsk 'ask-2' $null 'C:\a' 'T' $at1 ($now + $hour))) $true $none $null
    Add-CiCase 'a 529 waits, has no reset even with one' $none @((New-CiAsk 'ask-2' 'overloaded' 'C:\a' 'T' $at1 ($now + $hour))) $true $none $null
    Add-CiCase 'a restart that ran out of memory' $none @((New-CiAsk 'ask-2' 'restart' 'C:\a' 'T' $at1 ($now + $hour) 'oom')) $true $none $null
    Add-CiCase 'a restart that crashed' $none @((New-CiAsk 'ask-2' 'restart' 'C:\a' 'T' $at1 $null 'crash')) $true $none $null
    Add-CiCase 'a restart with another cause' $none @((New-CiAsk 'ask-2' 'restart' 'C:\a' 'T' $at1 $null 'reload')) $true $none $null
    Add-CiCase 'a restart with no cause' $none @((New-CiAsk 'ask-2' 'restart' 'C:\a' 'T' $at1 $null $null)) $true $none $null
    Add-CiCase 'why in capitals' $none @((New-CiAsk 'ask-2' 'OVERLOADED' 'C:\a' 'T' $at1 $null), (New-CiAsk 'ask-3' 'Restart' 'C:\a' 'T' $at1 $null 'OOM')) $true $none $null
    Add-CiCase 'the time of the cut-off none, and 0' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' 'T' $null $null), (New-CiAsk 'ask-3' 'limit' 'C:\a' 'T' 0 $null)) $true $none $null
    Add-CiCase 'an ask chat the rows list is not listed twice' @($cut1) @((New-CiAsk 'ccc-1' 'limit' 'C:\a' 'T' $at1 $null), (New-CiAsk 'ask-2' 'limit' 'C:\a' 'T' $at1 $null)) $true $none $null
    Add-CiCase 'an ask chat in other case is the same chat' @($open1) @((New-CiAsk 'AAA-1' 'limit' 'C:\a' 'T' $at1 $null)) $true $none $null
    Add-CiCase 'the ask lists a chat once' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' 'First' $at1 $null), (New-CiAsk 'ask-2' 'limit' 'C:\a' 'Second' $at1 $null)) $true $none $null
    Add-CiCase 'an ask chat with no id, a null one' $none @((New-CiAsk $null 'limit' 'C:\a' 'T' $at1 $null), $null, (New-CiAsk '' 'limit' 'C:\a' 'T' $at1 $null), (New-CiAsk 'ask-2' 'limit' 'C:\a' 'T' $at1 $null)) $true $none $null
    Add-CiCase 'rows come first, the ask after, in the one section' @($open1, $cut1) @((New-CiAsk 'ask-2' 'limit' 'C:\a' 'T' $at1 $null)) $true $none $null
    Add-CiCase 'a cwd with a trailing slash' $none @((New-CiAsk 'ask-2' 'limit' 'C:\work\proj\' 'T' $at1 $null), (New-CiAsk 'ask-3' 'limit' 'C:\work\proj\\' 'T' $at1 $null)) $true $none $null
    Add-CiCase 'a cwd with forward slashes' $none @((New-CiAsk 'ask-2' 'limit' '/home/me/proj/' 'T' $at1 $null), (New-CiAsk 'ask-3' 'limit' 'C:/mixed\sep/leaf' 'T' $at1 $null)) $true $none $null
    Add-CiCase 'a cwd in a folder of a network share' $none @((New-CiAsk 'ask-2' 'limit' '\\server\share\dir' 'T' $at1 $null), (New-CiAsk 'ask-3' 'limit' '\\server\share\dir\sub\' 'T' $at1 $null)) $true $none $null
    Add-CiCase 'a cwd with no folder, empty, none' $none @((New-CiAsk 'ask-2' 'limit' 'proj' 'T' $at1 $null), (New-CiAsk 'ask-3' 'limit' '' 'T' $at1 $null), (New-CiAsk 'ask-4' 'limit' $null 'T' $at1 $null)) $true $none $null
    Add-CiCase 'a cwd of one slash has no leaf' $none @((New-CiAsk 'ask-2' 'limit' '/' 'T' $at1 $null)) $true $none $null
    Add-CiCase 'a cwd of backslashes has no leaf' $none @((New-CiAsk 'ask-2' 'limit' '\' 'T' $at1 $null), (New-CiAsk 'ask-3' 'limit' '\\' 'T' $at1 $null), (New-CiAsk 'ask-4' 'limit' '//' 'T' $at1 $null), (New-CiAsk 'ask-5' 'limit' '/\/' 'T' $at1 $null)) $true $none $null
    Add-CiCase 'a cwd with no leaf after one with a leaf' $none @((New-CiAsk 'ask-2' 'limit' 'C:\work\proj' 'T' $at1 $null), (New-CiAsk 'ask-3' 'limit' '/' 'T' $at1 $null), (New-CiAsk 'ask-4' 'limit' 'C:\other' 'T' $at1 $null)) $true $none $null
    Add-CiCase 'a cwd in Hangul and astral' $none @((New-CiAsk 'ask-2' 'limit' (U 'C:\\\ud55c\uae00\\\ud504\ub85c\uc81d\ud2b8 \ud83d\ude00') 'T' $at1 $null)) $true $none $null
    Add-CiCase 'a title none, empty, blanks' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' $null $at1 $null), (New-CiAsk 'ask-3' 'limit' 'C:\a' '' $at1 $null), (New-CiAsk 'ask-4' 'limit' 'C:\a' "   `t " $at1 $null)) $true $none $null
    Add-CiCase 'a title with runs of white space' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' "  fix   the`tbug`n now  " $at1 $null)) $true $none $null
    Add-CiCase 'a title of 80, and of 81' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' ('a' * 80) $at1 $null), (New-CiAsk 'ask-3' 'limit' 'C:\a' ('b' * 81) $at1 $null)) $true $none $null
    Add-CiCase 'a title cut where a blank ends the cut' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' (('a' * 79) + ' ' + ('b' * 20)) $at1 $null)) $true $none $null
    Add-CiCase 'a long title in Hangul and one in astral' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' ($ko * 50) $at1 $null), (New-CiAsk 'ask-3' 'limit' 'C:\a' ($star * 50) $at1 $null)) $true $none $null
    Add-CiCase 'a title with Hangul and astral that fits' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' "$ko $star" $at1 $null)) $true $none $null
    Add-CiCase 'no path says empty' $none @((New-CiAsk 'ask-2' 'limit' 'C:\a' 'T' $at1 $null $null $null), (New-CiAsk 'ask-3' 'limit' 'C:\a' 'T' $at1 $null $null (U 'C:\\\ud55c\uae00.jsonl'))) $true $none $null
    # the recent chats
    $p1 = New-CiPool 'pool-01' 'claude' 'Newest chat' 'C:\r\1.jsonl' 30
    $ages = @(0, 55, 65, 125, 3595, 3605, 7300, 86395, 86405, 190000, 2591995, 2592005, 5200000, 31535995, 31536005, 94608005)
    $aged = @(for ($i = 0; $i -lt $ages.Count; $i++) { New-CiPool ('age-{0:00}' -f $i) $(if ($i % 2) { 'codex' } else { 'claude' }) "Chat of age $($ages[$i])" "C:\r\age$i.jsonl" $ages[$i] })
    Add-CiCase 'one recent chat' $none $none $false @($p1) $null
    Add-CiCase 'every age word at its thresholds' $none $none $false $aged $null
    Add-CiCase 'a chat in the future is now' $none $none $false @((New-CiPool 'pool-02' 'claude' 'Ahead' 'C:\r\2.jsonl' (-300))) $null
    Add-CiCase 'no time says only the provider' $none $none $false @((New-CiPool 'pool-03' 'codex' 'Undated' 'C:\r\3.jsonl' $null)) $null
    Add-CiCase 'path, title and provider none say empty' $none $none $false @((New-CiPool 'pool-04' $null $null $null 120)) $null
    Add-CiCase 'Hangul and astral title' $none $none $false @((New-CiPool 'pool-05' 'claude' "$ko $star" (U 'C:\\\ud55c\uae00.jsonl') 7300)) $null
    Add-CiCase 'no pool at all' $none $none $false $null $null
    Add-CiCase 'an empty pool' $none $none $false $none $null
    Add-CiCase 'a chat the rows list is not recent' @($open1) $none $false @((New-CiPool 'aaa-1' 'claude' 'Fix the parser' 'C:\r\a.jsonl' 90), $p1) $null
    Add-CiCase 'a chat the rows list in other case' @($open1) $none $false @((New-CiPool 'AAA-1' 'claude' 'Fix the parser' 'C:\r\a.jsonl' 90), $p1) $null
    Add-CiCase 'a chat the ask lists is not recent' $none @($ask1) $true @((New-CiPool 'ask-1' 'claude' 'Ask chat one' 'C:\r\a.jsonl' 90), $p1) $null
    Add-CiCase 'a chat the ask would list with the rows on is recent' $none @($ask1) $false @((New-CiPool 'ask-1' 'claude' 'Ask chat one' 'C:\r\a.jsonl' 90), $p1) $null
    $many = @(for ($i = 1; $i -le 60; $i++) { New-CiPool ('many-{0:00}' -f $i) $(if ($i % 3) { 'claude' } else { 'codex' }) "Chat number $i of many" "C:\m\$i.jsonl" (120 * $i) })
    Add-CiCase 'sixty in the pool: the first 30' $none $none $false $many $null
    Add-CiCase 'sixty in the pool, a blank search: the first 30' $none $none $false $many "  `t "
    Add-CiCase 'sixty in the pool, searched: the first 50' $none $none $false $many 'chat'
    Add-CiCase 'a search that fits 11 of the sixty' $none $none $false $many 'number 5'
    $listed = @(for ($i = 1; $i -le 6; $i++) { New-CiRow 'session' ('many-{0:00}' -f ($i * 2)) 'idle' "Open $i" 'p' 'C:\p' 'x' 'idle' })
    Add-CiCase 'chats listed above do not count toward the 30' $listed $none $false $many $null
    Add-CiCase 'chats listed above do not count toward the 50' $listed $none $false $many 'of many'
    $pool31 = @(for ($i = 1; $i -le 31; $i++) { New-CiPool ('edge-{0:00}' -f $i) 'claude' "Edge $i" "C:\e\$i.jsonl" (60 * $i) })
    Add-CiCase 'thirty-one in the pool: 30 shown' $none $none $false $pool31 $null
    Add-CiCase 'thirty in the pool: all shown' $none $none $false @($pool31[0..29]) $null
    $searchable = @(
        (New-CiPool 's-1' 'claude' 'Fix the Parser' 'C:\s\1' 100), (New-CiPool 's-2' 'codex' 'Write docs' 'C:\s\2' 200), (New-CiPool 's-3' 'claude' "$ko search $star" 'C:\s\3' 300),
        (New-CiPool 's-4' 'claude' 'Release notes' 'C:\s\4' 400), (New-CiPool 's-5' 'claude' (U 'Istanbul \u0130') 'C:\s\5' 500), (New-CiPool 's-6' 'claude' (U '\u039f\u0394\u039f\u03a3') 'C:\s\6' 600),
        (New-CiPool 's-7' 'claude' (U 'Stra\u00dfe') 'C:\s\7' 700))
    Add-CiCase 'a search: one word' $none $none $false $searchable 'parser'
    Add-CiCase 'a search in capitals' $none $none $false $searchable 'PARSER'
    Add-CiCase 'a search: every word, any order' $none $none $false $searchable 'the fix'
    Add-CiCase 'a search: one word missing' $none $none $false $searchable 'fix nothing'
    Add-CiCase 'a search matches the title, not the provider' $none $none $false $searchable 'codex'
    Add-CiCase 'a search: spaces and tabs around' $none $none $false $searchable "  fix `t the  "
    Add-CiCase 'a search in Hangul' $none $none $false $searchable $ko
    Add-CiCase 'a search with an astral character' $none $none $false $searchable $star
    Add-CiCase 'dotted capital I in the title, a plain i searched' $none $none $false $searchable 'istanbul i'
    Add-CiCase 'dotted capital I searched as itself' $none $none $false $searchable (U '\u0130')
    Add-CiCase 'capital sigma lowers to sigma, not final sigma' $none $none $false $searchable (U '\u03bf\u03b4\u03bf\u03c3')
    Add-CiCase 'a final sigma is not capital sigma' $none $none $false $searchable (U '\u03bf\u03b4\u03bf\u03c2')
    Add-CiCase 'sharp s is not ss' $none $none $false $searchable 'strasse'
    Add-CiCase 'nothing matches' $none $none $false $searchable 'zzz'
    Add-CiCase 'the search leaves the rows alone' @($open1, $cut1) $none $false $searchable 'parser'
    Add-CiCase 'rows, an ask and a pool together' @($open1, $cut1, $open2) @($ask1) $true @((New-CiPool 'aaa-2' 'claude' 'Write docs' 'C:\r\w.jsonl' 90), (New-CiPool 'ask-1' 'claude' 'Ask chat one' 'C:\r\a.jsonl' 90), $p1) $null
}

function ConvertTo-NvConsoleChatItem($Item, $RowsIn) {
    $made = $true
    foreach ($r in $RowsIn) { if ($null -ne $r -and [object]::ReferenceEquals($r, $Item.Row)) { $made = $false } }
    $row = 'snapshot'
    if ($made) {
        $row = [ordered]@{}
        foreach ($p in $Item.Row.PSObject.Properties) { $row[$p.Name] = $p.Value }
    }
    return [ordered]@{
        key = $Item.Key; kind = $Item.Kind; provider = $Item.Provider; id = $Item.Id; title = $Item.Title; project = $Item.Project
        cwd = $Item.Cwd; path = $Item.Path; state = $Item.State; status = $Item.Status; live = $Item.Live; row = $row
    }
}

function Get-NvConsoleAnswer_chatItems($In) {
    $rows = @($In.rows)
    $dt = { param($ms) if ($null -eq $ms) { $null } else { [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$ms).LocalDateTime } }
    $text = @{}
    foreach ($p in $In.text.PSObject.Properties) { $text[$p.Name] = [pscustomobject]@{ Path = $p.Value } }
    $stamp = [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$In.now).UtcDateTime.ToString('o')
    $r = Use-NvTimeZone 'UTC' {
        # [DateTime]::Now follows the pinned zone on Core and not on 5.1: read in here, where Get-ChatAge reads it
        $real = [datetime]::Now
        $pool = $null
        if ($null -ne $In.pool) {
            $pool = @(foreach ($p in @($In.pool)) {
                    [pscustomobject]@{
                        Row = [pscustomobject]@{ Id = $p.id; Provider = $p.provider; Title = $p.title; Path = $p.path }
                        When = $(if ($null -ne $p.ageSecs) { $real.AddSeconds(-[double]$p.ageSecs) } else { $null })
                        Hay = ([string]$p.title).ToLowerInvariant()
                    }
                })
        }
        $ask = @(foreach ($a in @($In.askItems)) {
                if ($null -eq $a) { $null } else { [pscustomobject]@{ Id = $a.id; Cwd = $a.cwd; Title = $a.title; At = (& $dt $a.at); Why = $a.why; Cause = $a.cause; ResetsAt = (& $dt $a.resetsAt); Path = $a.path } }
            })
        # Split-Path of a cwd that is only slashes fails to bind its empty
        # path. Whether that ends the list or only leaves the folder name null
        # depends on the caller (a try, or Stop, ends it; at the top level the
        # statement alone is dropped), so the case says only that it throws.
        try { Use-NvClock $stamp { Get-ChatConsoleChatList -Rows $rows -AskItems $ask -RowsOff ([bool]$In.rowsOff) -Pool $pool -Search $In.search -Text $text } }
        catch { $null }
    }
    if ($null -eq $r) { return [ordered]@{ throws = $true } }
    return [ordered]@{
        cutOff = @($r.CutOff | ForEach-Object { ConvertTo-NvConsoleChatItem $_ $rows })
        open = @($r.Open | ForEach-Object { ConvertTo-NvConsoleChatItem $_ $rows })
        recent = @($r.Recent | ForEach-Object { ConvertTo-NvConsoleChatItem $_ $rows })
    }
}

# --- the vector ----------------------------------------------------------------
Register-NvVector -Name 'overlay-console' -About "The Slint console's pure parts, each kind answered from the real src/console.ps1 function it ports (docs/console-slint-spec.md 5.1): placement is Get-ChatConsolePlacement" -Cases {
    foreach ($f in @(Get-Command -CommandType Function -Name 'Get-NvConsoleCases_*' | Sort-Object { $_.Name })) {
        & $f.Name
    }
} -Expect {
    param($In, $Name)
    $fn = "Get-NvConsoleAnswer_$([string]$In.kind)"
    if (-not (Get-Command -CommandType Function -Name $fn -ErrorAction SilentlyContinue)) { throw "a case of kind '$($In.kind)' has no $fn" }
    return (& $fn $In)
}
