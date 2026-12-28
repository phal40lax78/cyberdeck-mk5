# tests/vectors/overlay-actions.ps1: the panel's settings, the chip's reload
# answer, the crash and auto-continue switches and the answered-jobs close, as
# the Rust host does them itself (native/overlay/collect/src/actions.rs). The
# generator for native/vectors/overlay-actions.json; the runner is
# native/overlay/collect/tests/actions.rs.
#
# Every case is the whole step, Invoke-ChatOverlayActStep <op> <args>:
# - config: `config <name> <value>` (Set-ChatOverlayConfig under
#   Invoke-ChatOverlayPanelVerb's clamps)
# - crash: `crash-on` / `crash-off` (Set-ChatOverlayCrashVerb)
# - reload: `reload-answer <pid>:<id> reload|later` over the asks the panel has
# - auto: `auto-on` / `auto-ask` / `auto-off` (Invoke-ChatOverlayAutoVerbs and,
#   set on and not closing, Show-ChatOverlayAutoNotice)
# - notice: `auto-notice` (Show-ChatOverlayAutoNotice alone)
# - answered: `answered-jobs` (Find-ChatqJob -Exact, Complete-ChatqJob)
# - ask: `ask-answer` leave (Complete-ChatqResetAsk, Save-ChatqAskAnswer) and
#   a stale answer, `ask-watch` (Wait-ChatOverlayAskWatcher), and `startup`
#   (Start-ChatqReplyStanding, Request-ChatqWatcher when it stands,
#   Show-ChatOverlayAutoNotice). A continue and a timer's answer are
#   tests/vectors/overlay-ask-answer.ps1's: not here.
#   A watcher gone with a job queued is started again (Start-
#   ChatqWatcherProcess): a case with a `spawn` list runs under the step's own
#   seam, $script:ChatqSpawn, which records each launch (engine, exe, args,
#   the PowerShell watcher's command) and answers by the list: `ok` (a
#   watcher takes the lock), `false` (the start failed) or `throw`. The
#   answer then holds `spawns`, the strikes in data/native/fuse.json and the
#   lines of chatqd.log. `moves` has the clock move by the step's sleeps, so a
#   watcher that never comes is failed after its 10 s. The fixture: the tool's
#   root is <D>'s `root` (<R>), its loader says 9.9.9, `native` puts a
#   chatqd there that has passed preflight, `culture` is the step's, `ps` its
#   PowerShell and `env` the CHATQ_ variables it has.
#
# An answer is the step's done, say and request, the files after (config.json,
# auto-continue.json, data/reload-answer/*, the queue's jobs, jobs.log) and the
# overlay log lines (always: whether -Always). The clock is pinned and the zone
# UTC; a job file's stamps are made instants (<t:ms>), as pwsh 7 reads them as
# dates and writes them again in its own form. A path is <D>/x.
#
# Not here, because they differ on purpose (actions.rs): a config.json that
# will not read or that is no object is left as it is (the step writes {}
# over the first), a date string is kept as written (pwsh 7's step writes it
# again in its own form), an overlay section that is no object,
# a NaN opacity, and a job file that holds a list. Those are Rust-only tests.
# The .NET text of a failed parse or cast is cut from the answer's log line
# (<detail>): it differs by edition and the host words it its own way.

$script:NvActNow = '2026-10-15T05:00:00.000Z'

function New-NvActCase([string]$Name, [string]$Kind, $Fields) {
    $i = [ordered]@{ kind = $Kind }
    foreach ($k in $Fields.Keys) { $i[$k] = $Fields[$k] }
    [ordered]@{ name = $Name; input = $i }
}

function Get-NvActJob([string]$Id, [int]$Seq, [string]$State = 'needs-input', [string]$Title = 'Fix the build', $More = $null) {
    $o = [ordered]@{
        id = $Id; seq = $Seq; kind = 'prompt'; state = $State; sessionId = 'aaaaaaaa-0000-4000-8000-000000000001'
        title = $Title; createdAt = '2026-10-15T04:00:00.000Z'; runnerPid = 4242
        history = @([ordered]@{ at = '2026-10-15T04:00:00.000Z'; state = 'queued'; why = 'queued' }, [ordered]@{ at = '2026-10-15T04:10:00.000Z'; state = $State; why = 'asked' })
    }
    if ($More) { foreach ($k in $More.Keys) { $o[$k] = $More[$k] } }
    return $o
}

# --- the fixture -------------------------------------------------------------

function Set-NvActFiles($In, [string]$Dir) {
    $u8 = $script:NvUtf8
    foreach ($f in @('config', 'auto')) {
        if (-not (Get-NvHas $In $f) -or $null -eq $In.$f) { continue }
        $name = if ($f -eq 'config') { 'config.json' } else { 'auto-continue.json' }
        [IO.File]::WriteAllBytes((Join-Path $Dir $name), $u8.GetBytes([string]$In.$f))
    }
    foreach ($j in @(if (Get-NvHas $In 'jobs') { $In.jobs })) {
        $d = Join-Path $Dir 'queue'
        $null = New-Item -ItemType Directory -Path $d -Force
        $text = (ConvertTo-NvJson $j -Compress).Replace('{D}', $Dir.Replace('\', '\\'))
        [IO.File]::WriteAllBytes((Join-Path $d "$([string]$j.id).json"), $u8.GetBytes($text))
    }
    foreach ($f in @(if (Get-NvHas $In 'files') { $In.files })) {
        $p = Join-Path $Dir ([string]$f.path).Replace('/', [IO.Path]::DirectorySeparatorChar)
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
        [IO.File]::WriteAllBytes($p, $u8.GetBytes([string]$f.text))
    }
}

# --- the answer ---------------------------------------------------------------

function ConvertTo-NvActNorm($V, [string]$Dir, [bool]$Dates = $false) {
    # every path made <D>/x, slashes forward; with $Dates, a stamp an instant
    if ($null -eq $V) { return $null }
    if ($V -is [string]) {
        $s = $V
        if ($Dates -and $s -match '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(Z|[+-]\d\d:\d\d)$') {
            return '<t:' + [DateTimeOffset]::Parse($s, $script:NvInv).ToUnixTimeMilliseconds() + '>'
        }
        if ($s.StartsWith($Dir, [StringComparison]::OrdinalIgnoreCase)) { $s = '<D>' + $s.Substring($Dir.Length) }
        return $s.Replace('\', '/')
    }
    if ($V -is [System.Collections.IDictionary]) {
        $o = [ordered]@{}
        foreach ($k in @($V.PSBase.Keys)) { $o[[string]$k] = ConvertTo-NvActNorm $V[$k] $Dir $Dates }
        return $o
    }
    if ($V -is [System.Management.Automation.PSCustomObject]) {
        $o = [ordered]@{}
        foreach ($p in $V.PSObject.Properties) { $o[$p.Name] = ConvertTo-NvActNorm $p.Value $Dir $Dates }
        return $o
    }
    if ($V -is [System.Collections.IEnumerable]) { return , @(foreach ($x in $V) { , (ConvertTo-NvActNorm $x $Dir $Dates) }) }
    return $V
}

function Read-NvActFile([string]$Path, [string]$Dir, [bool]$Dates = $false) {
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    $text = [IO.File]::ReadAllText($Path, $script:NvUtf8)
    return ConvertTo-NvActNorm (Read-NvJson $text) $Dir $Dates
}

function Get-NvActFiles([string]$Dir) {
    $reload = [ordered]@{}
    $rd = Join-Path $Dir 'reload-answer'
    if (Test-Path -LiteralPath $rd) {
        foreach ($f in @(Get-ChildItem -LiteralPath $rd -File | Sort-Object Name)) { $reload[$f.Name] = Read-NvActFile $f.FullName $Dir }
    }
    $jobs = [ordered]@{}
    $qd = Join-Path $Dir 'queue'
    if (Test-Path -LiteralPath $qd) {
        foreach ($f in @(Get-ChildItem -LiteralPath $qd -File -Filter '*.json' | Sort-Object Name)) { $jobs[$f.Name] = Read-NvActFile $f.FullName $Dir $true }
    }
    $markers = $null
    $ad = Join-Path $Dir 'auto'
    if (Test-Path -LiteralPath $ad) {
        $markers = [ordered]@{}
        foreach ($f in @(Get-ChildItem -LiteralPath $ad -File | Sort-Object Name)) { $markers[$f.Name] = Read-NvActFile $f.FullName $Dir }
    }
    $jl = Join-Path $Dir 'logs\jobs.log'
    $jobsLog = @(if (Test-Path -LiteralPath $jl) { [IO.File]::ReadAllText($jl).Split("`n") | Where-Object { $_ } | ForEach-Object { ($_ -split '  ', 2)[1] } })
    $o = [ordered]@{
        config  = (Read-NvActFile (Join-Path $Dir 'config.json') $Dir)
        auto    = (Read-NvActFile (Join-Path $Dir 'auto-continue.json') $Dir)
        reload  = $reload
        jobs    = $jobs
        jobsLog = $jobsLog
    }
    # data/auto, where the ask's answers are marked: only where there is one
    if ($markers) { $o['markers'] = $markers }
    return $o
}

function Get-NvActStanding([string]$Dir) {
    # what a start leaves of the reply standing: data/replies.json and the
    # wake. `since` is the real clock's (UtcNow, which the pinned one does
    # not move) less a minute: said as such where it is
    $o = [ordered]@{}
    $p = Join-Path $Dir 'replies.json'
    if (Test-Path -LiteralPath $p) {
        $text = [IO.File]::ReadAllText($p, $script:NvUtf8)
        $want = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 60
        $text = [regex]::Replace($text, '("since"\s*:\s*)(\d{6,})', {
                param($m)
                if ([Math]::Abs([long]$m.Groups[2].Value - $want) -lt 30) { $m.Groups[1].Value + '"<now-60>"' } else { $m.Value }
            })
        try { $o['replies'] = ConvertTo-NvActNorm (Read-NvJson $text) $Dir $true }
        catch { $o['replies'] = $text }
    }
    $w = Join-Path $Dir 'wake'
    if (Test-Path -LiteralPath $w) { $o['wake'] = [IO.File]::ReadAllText($w).Trim() }
    return $o
}

function Get-NvActAsk([string[]]$Keys, [string[]]$Why = @()) {
    # the reset ask as the Rust host sends it (Ask::to_step_json)
    $items = @(for ($i = 0; $i -lt $Keys.Count; $i++) {
            $id = ($Keys[$i] -split '_')[0]
            $w = if ($i -lt $Why.Count -and $Why[$i]) { $Why[$i] } else { 'limit' }
            [ordered]@{
                id = $id; title = "Chat $i"; why = $w
                resetsAt = $(if ($w -eq 'restart') { $null } else { '2026-10-15T07:00:00.0000000Z' })
                at = '2026-10-15T04:30:00.0000000Z'; cwd = 'C:\p'; path = $null; cause = ''; group = 'g'
                limitUuid = ($Keys[$i] -split '_')[1]; mid = $null; hostPid = $null; tasks = @()
            }
        })
    return [ordered]@{ count = $Keys.Count; resetsAt = '2026-10-15T07:00:00.0000000Z'; items = $items; keys = $Keys; restart = @($Why | Where-Object { $_ -eq 'restart' }).Count; cause = ''; left = @() }
}

# the step under one case's rig, in a function of its own so that the log it
# defines is the tool's callees' to find
function Invoke-NvActRun($In, [string]$Dir, [scriptblock]$Do) {
    $script:NvActLog = [System.Collections.Generic.List[object]]::new()
    $script:ChatqAutoCache = $null
    function Write-ChatOverlayLog {
        param([string]$Text, [switch]$Always)
        [void]$script:NvActLog.Add([ordered]@{ text = $Text; always = [bool]$Always })
    }
    $lock = $null
    try {
        if ((Get-NvHas $In 'lock') -and $In.lock) { $lock = [IO.File]::Open((Join-Path $Dir ([string]$In.lock)), 'OpenOrCreate', 'ReadWrite', 'None') }
        return (& $Do)
    }
    finally {
        if ($lock) { $lock.Dispose() }
    }
}

function Use-NvActClock([bool]$Real, [scriptblock]$Do) {
    # the lock's 3 s of tries count on a clock that moves: a case that holds
    # it has the real one
    Use-NvTimeZone 'UTC' {
        if ($Real) { & $Do } else { Use-NvClock $script:NvActNow $Do }
    }
}

# --- a watcher started again --------------------------------------------------

function Set-NvActEnv([string]$Name, $Value) {
    # $null removes it: pwsh 7 would set it empty
    if ($null -eq $Value) { Remove-Item -LiteralPath "env:$Name" -EA SilentlyContinue }
    else { [Environment]::SetEnvironmentVariable($Name, [string]$Value) }
}

function ConvertTo-NvActSpawn($S, [string]$Dir, [string]$Root) {
    # a launch as the case compares it: the paths <R> and <D> (the longer
    # first), slashes forward, the encoded command as <encoded command> where
    # it is the command's
    $fix = {
        param($t)
        if ($null -eq $t) { return $null }
        $t = [string]$t
        foreach ($p in @($Root, $Dir) | Sort-Object Length -Descending) {
            $t = [regex]::Replace($t, [regex]::Escape($p), $(if ($p -eq $Root) { '<R>' } else { '<D>' }), 'IgnoreCase')
        }
        return $t.Replace('\', '/')
    }
    $args1 = @($S.args | ForEach-Object { [string]$_ })
    if ($S.engine -eq 'ps' -and [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($args1[-1])) -ceq $S.command) { $args1[-1] = '<encoded command>' }
    # a native launch's id is random (--launch-id <id>, last on its line)
    if ($S.engine -eq 'native' -and $args1.Count -ge 2 -and $args1[-2] -ceq '--launch-id') { $args1[-1] = '<launch id>' }
    return [ordered]@{ engine = $S.engine; exe = (& $fix $S.exe); args = @($args1 | ForEach-Object { & $fix $_ }); command = (& $fix $S.command) }
}

function Invoke-NvActRespawn($In, [string]$Dir, [string]$Op, $Args2) {
    # the step under the case's fixture (see the header), its launches kept
    $root = Join-Path $Dir 'root'
    $null = New-Item -ItemType Directory -Path $root -Force
    $loader = Join-Path $root 'Chat-Session-Agent-Mk5.ps1'
    $text = if (Get-NvHas $In 'loader') { [string]$In.loader } else { "`$script:ChatVersion = '9.9.9'`n" }
    [IO.File]::WriteAllBytes($loader, $script:NvUtf8.GetBytes($text))
    $was = @{ Root = $script:ChatRoot; Path = $script:ChatqScriptPath; Spawn = $script:ChatqSpawn; Culture = [Threading.Thread]::CurrentThread.CurrentCulture }
    $envWas = @{}
    foreach ($n in 'CHATQ_ENGINE', 'CHATQ_CHATQD', 'CHATQ_CLAUDE', 'CHATQ_CODEX', 'CHATQ_ANTIGRAVITY', 'CHATQ_COPILOTCLI') { $envWas[$n] = [Environment]::GetEnvironmentVariable($n); Set-NvActEnv $n $null }
    $script:NvActPs = [string]$In.ps
    $script:NvActSpawns = [System.Collections.Generic.List[object]]::new()
    $script:NvActOutcomes = @($In.spawn)
    $script:NvActCalls = 0
    $script:NvActHeld = $null
    # this block's own, so that they go with it: the step's PowerShell, and a
    # sleep that moves the pinned clock
    function Get-Process {
        [CmdletBinding()]
        param($Id, $Name)
        if ($PSBoundParameters.ContainsKey('Id') -and $Id -eq $PID) { return [pscustomobject]@{ Path = $script:NvActPs } }
        Microsoft.PowerShell.Management\Get-Process @PSBoundParameters
    }
    if ((Get-NvHas $In 'moves') -and $In.moves) {
        function Start-Sleep {
            param([int]$Milliseconds = 0, [int]$Seconds = 0)
            Set-NvClock ($script:NvClock.AddMilliseconds($Milliseconds + 1000 * $Seconds).ToUniversalTime().ToString('o'))
        }
    }
    try {
        $script:ChatRoot = $root
        $script:ChatqScriptPath = $loader
        if ((Get-NvHas $In 'native') -and $In.native) {
            $bin = Join-Path $root 'bin\9.9.9\x86_64-pc-windows-msvc\chatqd.exe'
            $null = New-Item -ItemType Directory -Path (Split-Path -Parent $bin) -Force
            [IO.File]::WriteAllBytes($bin, [byte[]](1, 2, 3))
            Add-ChatqNativeVerified (Get-ChatqNativeIdentity $bin) '9.9.9'
        }
        if (Get-NvHas $In 'env') { foreach ($p in $In.env.PSObject.Properties) { Set-NvActEnv $p.Name $p.Value } }
        if (Get-NvHas $In 'culture') { [Threading.Thread]::CurrentThread.CurrentCulture = [Globalization.CultureInfo]::GetCultureInfo([string]$In.culture) }
        $script:ChatqSpawn = {
            param($l)
            $i = $script:NvActCalls
            $script:NvActCalls = $i + 1
            [void]$script:NvActSpawns.Add([ordered]@{ engine = [string]$l.Engine; exe = [string]$l.Exe; args = @($l.Args); command = $(if ($l.Command) { [string]$l.Command } else { $null }) })
            $o = if ($i -lt @($script:NvActOutcomes).Count) { [string]@($script:NvActOutcomes)[$i] } else { 'ok' }
            if ($o -eq 'throw') { throw 'boom' }
            if ($o -eq 'false') { return $false }
            $script:NvActHeld = [IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
            return $true
        }
        $r = Invoke-ChatOverlayActStep $Op $Args2
        $spawns = @($script:NvActSpawns | ForEach-Object { ConvertTo-NvActSpawn $_ $Dir $root })
        return [pscustomobject]@{ Result = $r; Spawns = $spawns }
    }
    finally {
        if ($script:NvActHeld) { $script:NvActHeld.Dispose(); $script:NvActHeld = $null }
        [Threading.Thread]::CurrentThread.CurrentCulture = $was.Culture
        foreach ($n in $envWas.Keys) { Set-NvActEnv $n $envWas[$n] }
        $script:ChatRoot = $was.Root
        $script:ChatqScriptPath = $was.Path
        $script:ChatqSpawn = $was.Spawn
    }
}

function Get-NvActNative([string]$Dir) {
    # what a launch leaves of its decision: the strikes in data/native/fuse.json
    # and chatqd.log's lines, each only where there is one
    $o = [ordered]@{}
    $f = Join-Path $Dir 'native\fuse.json'
    if (Test-Path -LiteralPath $f) {
        $j = Read-NvJson ([IO.File]::ReadAllText($f, $script:NvUtf8))
        $o['strikes'] = @(@($j.strikes) | ForEach-Object { [ordered]@{ why = [string]$_.why; pid = $_.pid } })
    }
    $l = Join-Path $Dir 'logs\chatqd.log'
    if (Test-Path -LiteralPath $l) {
        $o['chatqdLog'] = @([IO.File]::ReadAllText($l, $script:NvUtf8).Split("`n") | Where-Object { $_ } | ForEach-Object { ($_ -split '  ', 2)[1] })
    }
    return $o
}

Register-NvVector -Name 'overlay-actions' -About 'The panel''s settings, the chip''s reload answer, the crash and auto-continue switches and the answered-jobs close as the Rust host does them itself: Invoke-ChatOverlayActStep config, reload-answer, crash-on|off, auto-on|ask|off, auto-notice and answered-jobs, as the done and events they answer and the config.json, auto-continue.json, reload-answer files, job files, jobs.log and log lines they leave' -Cases {
    $ko = U '\uD55C\uAE00'
    $mc = { param($n, $k, $f) New-NvActCase $n $k $f }

    # --- config: opacity ---------------------------------------------------------
    foreach ($v in @('0.85', '0.1', '1.5', '1', '0', '.5', '0.126', '0.125', '0.135', '0.285', '0.3', '1.0', '1e0', '5e-1', '1,5', '+0.7', '-0.7', 'Infinity', '-Infinity', 'infinity', '1e400', 'abc', '0x10', '', '0.5.5')) {
        & $mc "config opacity '$v'" 'config' ([ordered]@{ op = 'config'; verb = "config opacity $v" })
    }
    & $mc 'config opacity with no value' 'config' ([ordered]@{ op = 'config'; verb = 'config opacity' })
    & $mc 'config opacity over an old value' 'config' ([ordered]@{ op = 'config'; verb = 'config opacity 0.62'; config = '{"overlay":{"opacity":0.9,"maxRows":9}}' })

    # --- config: the whole numbers -------------------------------------------------
    foreach ($name in @(
            ,@('maxRows', @('12', '0', '1', '30', '31', '99', '-5', '12.5', '13.5', '12.4', '0x10', '1e1', '', 'abc', '2147483648'))
            ,@('hudSize', @('120', '10', '50', '200', '500'))
            ,@('characterSize', @('120', '49', '201'))
            ,@('recent', @('0', '7', '20', '25', '-3'))
        )) {
        foreach ($v in $name[1]) {
            & $mc "config $($name[0]) '$v'" 'config' ([ordered]@{ op = 'config'; verb = "config $($name[0]) $v" })
        }
    }
    & $mc 'config maxRows with no value' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows' })

    # --- config: the other names, kept as written -----------------------------------
    & $mc 'config theme dark' 'config' ([ordered]@{ op = 'config'; verb = 'config theme dark' })
    & $mc 'config theme with no value' 'config' ([ordered]@{ op = 'config'; verb = 'config theme' })
    & $mc 'config a number stays a string' 'config' ([ordered]@{ op = 'config'; verb = 'config skin 12' })
    & $mc 'config Opacity in capitals is no clamp, and sets the key that is there' 'config' ([ordered]@{ op = 'config'; verb = 'config Opacity 0.2'; config = '{"overlay":{"opacity":0.9,"maxRows":9}}' })
    & $mc 'config MAXROWS in capitals is a string over maxRows' 'config' ([ordered]@{ op = 'config'; verb = 'config MAXROWS 99'; config = '{"overlay":{"maxRows":9}}' })

    # --- config: the file it works on ----------------------------------------------
    & $mc 'config no config.json' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows 5' })
    & $mc 'config an empty config.json' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows 5'; config = '' })
    & $mc 'config a config.json of white space' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows 5'; config = "  `n" })
    & $mc 'config an empty list' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows 5'; config = '[]' })
    & $mc 'config null' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows 5'; config = 'null' })
    & $mc 'config an empty object' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows 5'; config = '{}' })
    & $mc 'config the other keys are kept' 'config' ([ordered]@{ op = 'config'; verb = 'config recent 3'
            config = '{"autoContinue":"on","phone":{"key":{"value":"abc==","protected":true},"paired":["a","b"],"n":1.5,"big":10000000000,"none":null,"t":true},"overlay":{"theme":"dark","maxRows":9,"x":{"y":[1,2,{"z":"' + $ko + '"}]}},"note":"' + $ko + ' \u00e9 \" \\ /"}' })
    & $mc 'config an overlay section of null' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows 5'; config = '{"a":1,"overlay":null}' })
    & $mc 'config an overlay section of an empty list' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows 5'; config = '{"a":1,"overlay":[]}' })
    & $mc 'config an overlay section of an empty object' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows 5'; config = '{"overlay":{},"a":1}' })
    & $mc 'config the key Overlay in capitals is the section' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows 5'; config = '{"Overlay":{"theme":"dark"}}' })
    & $mc 'config the lock is held' 'config' ([ordered]@{ op = 'config'; verb = 'config maxRows 5'; lock = 'config.lock'; real = $true })

    # --- crash ---------------------------------------------------------------------
    & $mc 'crash-on, no config' 'crash' ([ordered]@{ op = 'crash-on'; verb = 'crash-on' })
    & $mc 'crash-off, no config' 'crash' ([ordered]@{ op = 'crash-off'; verb = 'crash-off' })
    & $mc 'crash-on, already on' 'crash' ([ordered]@{ op = 'crash-on'; verb = 'crash-on'; config = '{"autoContinueCrash":true,"a":1}' })
    & $mc 'crash-off, on' 'crash' ([ordered]@{ op = 'crash-off'; verb = 'crash-off'; config = '{"autoContinueCrash":true,"a":1}' })
    & $mc 'crash-off, already off' 'crash' ([ordered]@{ op = 'crash-off'; verb = 'crash-off'; config = '{"autoContinueCrash":false}' })
    & $mc 'crash-on, off' 'crash' ([ordered]@{ op = 'crash-on'; verb = 'crash-on'; config = '{"autoContinueCrash":false,"overlay":{"maxRows":4}}' })
    foreach ($w in @('"on"', '"true"', '" ON "', '"TRUE"', '"yes"', '"off"', '1', '0', 'null', '"1"')) {
        & $mc "crash-on, autoContinueCrash $w" 'crash' ([ordered]@{ op = 'crash-on'; verb = 'crash-on'; config = '{"autoContinueCrash":' + $w + '}' })
        & $mc "crash-off, autoContinueCrash $w" 'crash' ([ordered]@{ op = 'crash-off'; verb = 'crash-off'; config = '{"autoContinueCrash":' + $w + '}' })
    }
    & $mc 'crash-off, the key in capitals' 'crash' ([ordered]@{ op = 'crash-off'; verb = 'crash-off'; config = '{"AutoContinueCrash":true}' })
    & $mc 'crash-ON in capitals' 'crash' ([ordered]@{ op = 'crash-on'; verb = 'crash-ON' })
    & $mc 'crash-on keeps the other keys, Korean too' 'crash' ([ordered]@{ op = 'crash-on'; verb = 'crash-on'; config = '{"phone":{"k":"' + $ko + '"},"autoContinue":"ask"}' })

    # --- reload-answer ---------------------------------------------------------------
    $asks = @([ordered]@{ pid = 4100; id = 'r1'; window = 'proj-a' }, [ordered]@{ pid = 4200; id = 'r2'; window = '' }, [ordered]@{ pid = 4300; id = 'r3'; window = $ko })
    & $mc 'reload-answer reload' 'reload' ([ordered]@{ op = 'reload-answer'; verb = 'reload-answer 4100:r1 reload'; reloads = $asks })
    & $mc 'reload-answer later' 'reload' ([ordered]@{ op = 'reload-answer'; verb = 'reload-answer 4100:r1 later'; reloads = $asks })
    & $mc 'reload-answer reload, a window with no name' 'reload' ([ordered]@{ op = 'reload-answer'; verb = 'reload-answer 4200:r2 reload'; reloads = $asks })
    & $mc 'reload-answer later, a window with no name' 'reload' ([ordered]@{ op = 'reload-answer'; verb = 'reload-answer 4200:r2 later'; reloads = $asks })
    & $mc 'reload-answer reload, a Korean window' 'reload' ([ordered]@{ op = 'reload-answer'; verb = 'reload-answer 4300:r3 reload'; reloads = $asks })
    & $mc 'reload-answer for an ask no window has' 'reload' ([ordered]@{ op = 'reload-answer'; verb = 'reload-answer 4100:zz reload'; reloads = $asks })
    & $mc 'reload-answer with no asks' 'reload' ([ordered]@{ op = 'reload-answer'; verb = 'reload-answer 4100:r1 reload'; reloads = @() })
    & $mc 'reload-answer, the id in capitals is another ask' 'reload' ([ordered]@{ op = 'reload-answer'; verb = 'reload-answer 4100:R1 reload'; reloads = $asks })
    & $mc 'reload-answer, the first ask of two with one key' 'reload' ([ordered]@{ op = 'reload-answer'; verb = 'reload-answer 4100:r1 later'; reloads = @([ordered]@{ pid = 4100; id = 'r1'; window = 'first' }, [ordered]@{ pid = 4100; id = 'r1'; window = 'second' }) })
    & $mc 'reload-answer, an id with a quote and a slash' 'reload' ([ordered]@{ op = 'reload-answer'; verb = 'reload-answer 4100:a"b/c reload'; reloads = @([ordered]@{ pid = 4100; id = 'a"b/c'; window = 'w' }) })
    & $mc 'reload-answer over the answer there already' 'reload' ([ordered]@{ op = 'reload-answer'; verb = 'reload-answer 4100:r1 later'; reloads = $asks })

    # --- auto-on, auto-ask, auto-off ---------------------------------------------------
    foreach ($v in @('auto-on', 'auto-ask', 'auto-off')) {
        foreach ($closing in $false, $true) {
            & $mc "$v from no config, closing $closing" 'auto' ([ordered]@{ op = $v; verb = $v; closing = $closing })
        }
    }
    & $mc 'auto-ON in capitals is kept as written' 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-ON'; closing = $false })
    & $mc 'auto-Ask in capitals is kept as written' 'auto' ([ordered]@{ op = 'auto-ask'; verb = 'auto-Ask'; closing = $false })
    foreach ($m in @('"on"', '"ask"', '"off"', 'true', 'false', '"false"', '" ON "', '"maybe"', 'null', '3')) {
        & $mc "auto-on over autoContinue $m" 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-on'; closing = $false; config = '{"autoContinue":' + $m + ',"keep":1}' })
        & $mc "auto-off over autoContinue $m" 'auto' ([ordered]@{ op = 'auto-off'; verb = 'auto-off'; closing = $false; config = '{"autoContinue":' + $m + ',"keep":1}' })
    }
    & $mc 'auto-on over on, noticed already' 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-on'; closing = $false; config = '{"autoContinue":"on"}'; auto = '{"v":1,"since":"2026-10-14T00:00:00.0000000Z","noticed":true,"told":false,"chats":{},"streak":{}}' })
    & $mc 'auto-on over on, not noticed yet: since kept, the notice said' 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-on'; closing = $false; config = '{"autoContinue":"on"}'; auto = '{"v":1,"since":"2026-10-14T00:00:00.0000000Z","noticed":false,"told":false,"chats":{},"streak":{}}' })
    & $mc 'auto-on over off, noticed already: since is now, no notice' 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-on'; closing = $false; config = '{"autoContinue":"off"}'; auto = '{"v":1,"since":"2026-10-14T00:00:00.0000000Z","noticed":true,"told":false,"chats":{},"streak":{}}' })
    $rich = '{"v":1,"since":"2026-10-14T09:30:00.0000000+09:00","noticed":false,"told":true,"chats":{"s-b":{"auto":"never","at":"2026-10-14","title":"Bee ' + $ko + '"},"S-a":{"auto":"always","at":"x","title":"Ay"},"s-c":{"auto":"ask","at":"y","title":"drop me"}},"streak":{"s-b":2,"S-a":{"n":1,"uuid":"u-1"},"s-z":{"n":0,"uuid":null}}}'
    & $mc 'auto-on over ask, a state file with chats and streaks' 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-on'; closing = $true; config = '{"autoContinue":"ask"}'; auto = $rich })
    & $mc 'auto-off, a state file with chats and streaks is not touched' 'auto' ([ordered]@{ op = 'auto-off'; verb = 'auto-off'; closing = $false; config = '{"autoContinue":"on"}'; auto = $rich })
    & $mc 'auto-on over on, a state file with chats and streaks: noticed set, the rest written whole' 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-on'; closing = $false; config = '{"autoContinue":"on"}'; auto = $rich })
    & $mc 'auto-on over ask, a state file that is not JSON' 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-on'; closing = $true; config = '{"autoContinue":"ask"}'; auto = 'not json' })
    & $mc 'auto-on over ask, a state file with no since' 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-on'; closing = $true; config = '{"autoContinue":"ask"}'; auto = '{"v":1,"noticed":false}' })
    & $mc 'auto-on keeps the other keys, Korean too' 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-on'; closing = $false; config = '{"phone":{"k":"' + $ko + '"},"overlay":{"maxRows":4},"autoContinue":"ask"}' })
    & $mc 'auto-on, the key in capitals' 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-on'; closing = $false; config = '{"AutoContinue":"ask"}' })
    & $mc 'auto-on, the lock is held' 'auto' ([ordered]@{ op = 'auto-on'; verb = 'auto-on'; closing = $false; lock = 'config.lock'; real = $true })

    # --- auto-notice ---------------------------------------------------------------------
    & $mc 'auto-notice, on and not noticed' 'notice' ([ordered]@{ op = 'auto-notice'; verb = 'auto-notice'; config = '{"autoContinue":"on"}' })
    & $mc 'auto-notice, on and noticed' 'notice' ([ordered]@{ op = 'auto-notice'; verb = 'auto-notice'; config = '{"autoContinue":"on"}'; auto = '{"v":1,"since":null,"noticed":true,"told":false,"chats":{},"streak":{}}' })
    & $mc 'auto-notice, on, a state file with chats and streaks' 'notice' ([ordered]@{ op = 'auto-notice'; verb = 'auto-notice'; config = '{"autoContinue":"on"}'; auto = $rich })
    & $mc 'auto-notice, ask' 'notice' ([ordered]@{ op = 'auto-notice'; verb = 'auto-notice'; config = '{"autoContinue":"ask"}' })
    & $mc 'auto-notice, off' 'notice' ([ordered]@{ op = 'auto-notice'; verb = 'auto-notice'; config = '{"autoContinue":"off"}' })
    & $mc 'auto-notice, no files' 'notice' ([ordered]@{ op = 'auto-notice'; verb = 'auto-notice' })
    & $mc 'auto-notice, ON in capitals' 'notice' ([ordered]@{ op = 'auto-notice'; verb = 'auto-notice'; config = '{"autoContinue":"ON"}' })

    # --- answered-jobs --------------------------------------------------------------------
    $j1 = Get-NvActJob 'j1' 7
    & $mc 'answered: one job waiting for you' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j1'); jobs = @($j1) })
    & $mc 'answered: a job that is queued is left' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j1'); jobs = @((Get-NvActJob 'j1' 7 'queued')) })
    & $mc 'answered: a job that is running is left' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j1'); jobs = @((Get-NvActJob 'j1' 7 'running')) })
    & $mc 'answered: needs-input in capitals' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j1'); jobs = @((Get-NvActJob 'j1' 7 'Needs-Input')) })
    & $mc 'answered: no such job' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j9'); jobs = @($j1) })
    & $mc 'answered: no ids' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @(); jobs = @($j1) })
    & $mc 'answered: an empty id among them' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('', 'j1'); jobs = @($j1) })
    & $mc 'answered: the id in capitals' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('J1'); jobs = @($j1) })
    & $mc 'answered: the id with a hash' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('#j1'); jobs = @($j1) })
    & $mc 'answered: two of three' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j1', 'j2', 'j3'); jobs = @($j1, (Get-NvActJob 'j2' 8 'queued'), (Get-NvActJob 'j3' 9 'needs-input' "Fix $ko")) })
    & $mc 'answered: the same id twice is skipped once' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j1', 'j1'); jobs = @($j1) })
    & $mc 'answered: a job with its transcript to measure' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j1'); jobs = @((Get-NvActJob 'j1' 7 'needs-input' 'Fix the build' ([ordered]@{ path = '{D}/t/x.jsonl' }))); files = @([ordered]@{ path = 't/x.jsonl'; text = ('x' * 123) }) })
    & $mc 'answered: a job whose transcript is gone' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j1'); jobs = @((Get-NvActJob 'j1' 7 'needs-input' 'Fix the build' ([ordered]@{ path = '{D}/t/gone.jsonl' }))) })
    & $mc 'answered: a job with a result and a note already' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j1'); jobs = @((Get-NvActJob 'j1' 7 'needs-input' 'Fix the build' ([ordered]@{ result = [ordered]@{ kind = 'asked'; question = 'which one?' }; endLen = 5; note = 'keep me' }))) })
    & $mc 'answered: a title with a quote and Korean' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j1'); jobs = @((Get-NvActJob 'j1' 7 'needs-input' ('say "hi" ' + $ko))) })
    & $mc 'answered: a job with a non-ASCII id file' 'answered' ([ordered]@{ op = 'answered-jobs'; ids = @('j1'); jobs = @((Get-NvActJob 'j1' 7 'needs-input' 'Fix the build' ([ordered]@{ cwd = 'C:\p\hc'; model = 'x' }))) })

    # --- the reset ask: a leave, a stale answer, the watcher, the start -------------------
    $k1 = 'aaaaaaaa-0000-4000-8000-000000000001_lim-1'
    $k2 = 'bbbbbbbb-0000-4000-8000-000000000002_lim-2'
    $k3 = 'cccccccc-0000-4000-8000-000000000003_u3'
    $two = Get-NvActAsk @($k1, $k2)
    & $mc 'ask: leave one of two' 'ask' ([ordered]@{ op = 'ask-answer'; answer = 'leave'; cuts = @($k2); source = 'overlay'; ask = $two })
    & $mc 'ask: leave both, from the phone' 'ask' ([ordered]@{ op = 'ask-answer'; answer = 'leave'; cuts = @($k1, $k2); source = 'mac'; ask = $two })
    & $mc 'ask: leave with no source is overlay' 'ask' ([ordered]@{ op = 'ask-answer'; answer = 'leave'; cuts = @($k1); source = ''; ask = $two })
    & $mc 'ask: leave a restart cut-off has no reset and says why' 'ask' ([ordered]@{ op = 'ask-answer'; answer = 'leave'; cuts = @($k3); source = 'overlay'; ask = (Get-NvActAsk @($k1, $k3) @('', 'restart')) })
    & $mc 'ask: leave, the keys in capitals' 'ask' ([ordered]@{ op = 'ask-answer'; answer = 'leave'; cuts = @($k1.ToUpper()); source = 'overlay'; ask = $two })
    & $mc 'ask: leave a key the ask does not have is stale' 'ask' ([ordered]@{ op = 'ask-answer'; answer = 'leave'; cuts = @('zzzzzzzz-0000-4000-8000-000000000009_lim-9'); source = 'overlay'; ask = $two })
    & $mc 'ask: leave with no ask is stale' 'ask' ([ordered]@{ op = 'ask-answer'; answer = 'leave'; cuts = @($k1); source = 'overlay'; ask = $null })
    & $mc 'ask: leave with no keys is stale' 'ask' ([ordered]@{ op = 'ask-answer'; answer = 'leave'; cuts = @(); source = 'overlay'; ask = $two })
    & $mc 'ask: leave a cut-off answered before is left as it is' 'ask' ([ordered]@{ op = 'ask-answer'; answer = 'leave'; cuts = @($k1, $k2); source = 'overlay'; ask = $two; files = @([ordered]@{ path = "auto/$k1.json"; text = '{"at":"2026-10-14T00:00:00.0000000Z","answer":"continue","source":"mac","seq":[3]}' }) })
    & $mc 'ask: leave a key that would not make a file name is not marked' 'ask' ([ordered]@{ op = 'ask-answer'; answer = 'leave'; cuts = @('a_b c'); source = 'overlay'; ask = (Get-NvActAsk @('a_b c')) })
    & $mc 'ask-watch: a watcher up' 'ask' ([ordered]@{ op = 'ask-watch'; alive = $true; spawned = $false; lock = 'watcher.lock'; real = $true })
    & $mc 'ask-watch: a request, nothing queued' 'ask' ([ordered]@{ op = 'ask-watch'; alive = $false; spawned = $true })
    & $mc 'ask-watch: a watcher that was up, nothing queued' 'ask' ([ordered]@{ op = 'ask-watch'; alive = $true; spawned = $false })
    # --- startup: the reply standing ------------------------------------------------------
    # every case that stands holds watcher.lock or has a `spawn` list: none
    # starts a real watcher
    $on = '{"reply":{"on":true,"topic":"t","key":"k","listen":"always"}}'
    $st = { param($n, $f) $c = [ordered]@{ op = 'startup'; config = $on }; foreach ($k in $f.Keys) { $c[$k] = $f[$k] }; & $mc $n 'ask' $c }
    $rf = { param($t) [ordered]@{ path = 'replies.json'; text = $t } }
    $up = [ordered]@{ lock = 'watcher.lock'; real = $true }
    $sp = { param($n, $f) $c = [ordered]@{ spawn = @('ok'); ps = 'C:\fake\ps\powershell.exe' }; foreach ($k in $f.Keys) { $c[$k] = $f[$k] }; & $st $n $c }
    $su = { param($n, $f) $c = [ordered]@{}; foreach ($k in $up.Keys) { $c[$k] = $up[$k] }; foreach ($k in $f.Keys) { $c[$k] = $f[$k] }; & $st $n $c }
    & $sp 'startup standing: no replies.json, no watcher: started' ([ordered]@{})
    & $sp 'startup standing: the watcher does not start, standing all the same' ([ordered]@{ spawn = @('false') })
    & $su 'startup standing: a watcher up, the poke alone' ([ordered]@{})
    & $su 'startup standing: standing already' ([ordered]@{ files = @(& $rf '{"standing":true,"since":100,"lastId":"abc","openUntil":null}') })
    & $su 'startup standing: not standing, the window past' ([ordered]@{ files = @(& $rf '{"standing":false,"since":100,"lastId":"abc","openUntil":"2020-01-01T00:00:00.0000000Z"}') })
    & $su 'startup standing: not standing, a window still open' ([ordered]@{ files = @(& $rf '{"standing":false,"since":100,"lastId":"abc","openUntil":"2099-01-01T00:00:00.0000000Z"}') })
    & $su 'startup standing: listen in another case' ([ordered]@{ config = '{"reply":{"on":true,"topic":"t","key":"k","listen":"ALWAYS"}}' })
    foreach ($v in @('1', '"true"', '"TRUE"', '2', '"yes"', 'false')) {
        & $su "startup standing: on is $v" ([ordered]@{ config = '{"reply":{"on":' + $v + ',"topic":"t","key":"k","listen":"always"}}' })
    }
    & $su 'startup standing: replies.json that will not read' ([ordered]@{ files = @(& $rf '{not json') })
    & $st 'startup standing: replies.lock held' ([ordered]@{ lock = 'replies.lock'; real = $true })

    $q1 = Get-NvActJob 'j1' 1 'queued'
    $gone = [ordered]@{ op = 'ask-watch'; alive = $true; spawned = $false; jobs = @($q1); ps = 'C:\fake\ps\powershell.exe' }
    $mg = { param($n, $f) $c = [ordered]@{}; foreach ($k in $gone.Keys) { $c[$k] = $gone[$k] }; foreach ($k in $f.Keys) { $c[$k] = $f[$k] }; & $mc $n 'ask' $c }
    $cult = @{
        'en-US' = [ordered]@{ name = 'en-US'; timeSep = ':'; groupSep = ','; groupSizes = @(3) }
        'fi-FI' = [ordered]@{ name = 'fi-FI'; timeSep = '.'; groupSep = [string][char]0xA0; groupSizes = @(3) }
    }
    $en = [ordered]@{ native = $true; culture = 'en-US'; cultureBlock = $cult['en-US'] }
    $mn = { param($n, $f) $c = [ordered]@{ spawn = @('ok') }; foreach ($k in $en.Keys) { $c[$k] = $en[$k] }; foreach ($k in $f.Keys) { $c[$k] = $f[$k] }; & $mg $n $c }
    & $mg 'ask-watch: gone with a job queued, the PowerShell watcher is started' ([ordered]@{ spawn = @('ok') })
    & $mg 'ask-watch: gone, PowerShell 7 is the one started' ([ordered]@{ spawn = @('ok'); ps = 'C:\Program Files\PowerShell\7\pwsh.exe' })
    & $mg 'ask-watch: gone, CHATQ_CLAUDE and CHATQ_CODEX go into the command' ([ordered]@{ spawn = @('ok'); env = [ordered]@{ CHATQ_CLAUDE = "C:\it's\claude.cmd"; CHATQ_CODEX = 'C:\npm\codex.cmd' } })
    & $mg 'ask-watch: gone, CHATQ_ANTIGRAVITY goes into the command too' ([ordered]@{ spawn = @('ok'); env = [ordered]@{ CHATQ_CLAUDE = 'C:\c\claude.cmd'; CHATQ_ANTIGRAVITY = "C:\it's\agy.exe" } })
    foreach ($cn in 'en-US', 'fi-FI') {
        & $mg "ask-watch: gone, chatqd is started ($cn)" ([ordered]@{ spawn = @('ok'); native = $true; culture = $cn; cultureBlock = $cult[$cn] })
    }
    & $mn 'ask-watch: gone, chatqd is there but CHATQ_ENGINE says ps' ([ordered]@{ env = [ordered]@{ CHATQ_ENGINE = 'ps' } })
    & $mn 'ask-watch: gone, chatqd is there but config says ps' ([ordered]@{ config = '{"watcher":"ps"}' })
    & $mn 'ask-watch: gone, the loader says no version: the PowerShell watcher' ([ordered]@{ loader = "# no version here`n" })
    & $mn 'ask-watch: gone, a launch never acked is a strike, the PowerShell watcher is started' ([ordered]@{ files = @([ordered]@{ path = 'native/pending.json'; text = '{"pid":4242421,"version":"9.9.9","at":"2026-10-15T04:00:00.0000000Z"}' }) })
    & $mn 'ask-watch: gone, chatqd does not start: a strike, then the PowerShell watcher' ([ordered]@{ spawn = @('throw', 'ok') })
    & $mg 'ask-watch: gone, the PowerShell watcher does not start: failed after 10 s' ([ordered]@{ spawn = @('false'); moves = $true })
    & $mc 'ask-watch: a request, nothing comes: failed after 10 s' 'ask' ([ordered]@{ op = 'ask-watch'; alive = $false; spawned = $true; jobs = @($q1); spawn = @(); moves = $true; ps = 'C:\fake\ps\powershell.exe' })
    & $mc 'startup: no config' 'ask' ([ordered]@{ op = 'startup' })
    & $mc 'startup: replies off' 'ask' ([ordered]@{ op = 'startup'; config = '{"reply":{"on":false,"topic":"t","key":"k","listen":"always"}}' })
    & $mc 'startup: replies on, listening for alerts only' 'ask' ([ordered]@{ op = 'startup'; config = '{"reply":{"on":true,"topic":"t","key":"k","listen":"alerts"}}' })
    & $mc 'startup: replies on, always, no topic' 'ask' ([ordered]@{ op = 'startup'; config = '{"reply":{"on":true,"key":"k","listen":"always"}}' })
    & $mc 'startup: the switch on, not noticed: the notice' 'ask' ([ordered]@{ op = 'startup'; config = '{"autoContinue":"on"}' })
    & $mc 'startup: the switch on, noticed' 'ask' ([ordered]@{ op = 'startup'; config = '{"autoContinue":"on"}'; auto = '{"v":1,"since":null,"noticed":true,"told":false,"chats":{},"streak":{}}' })
} -Expect {
    param($In, $Name)
    $dir = Enter-NvData $Name
    $real = (Get-NvHas $In 'real') -and $In.real
    Set-NvActFiles $In $dir
    $a = [ordered]@{ verb = [string]$In.verb }
    if (Get-NvHas $In 'closing') { $a['closing'] = [bool]$In.closing }
    if (Get-NvHas $In 'reloads') { $a['reloads'] = @($In.reloads) }
    if (Get-NvHas $In 'ids') { $a['ids'] = @($In.ids) }
    foreach ($f in 'answer', 'source') { if (Get-NvHas $In $f) { $a[$f] = [string]$In.$f } }
    foreach ($f in 'alive', 'spawned') { if (Get-NvHas $In $f) { $a[$f] = [bool]$In.$f } }
    if (Get-NvHas $In 'cuts') { $a['keys'] = @($In.cuts) }
    if (Get-NvHas $In 'ask') { $a['ask'] = $In.ask }
    $args2 = (ConvertTo-Json -InputObject $a -Depth 6 -Compress) | ConvertFrom-Json
    $op = [string]$In.op
    return (Invoke-NvActRun $In $dir {
            Use-NvActClock $real {
                if ($Name -like '*over the answer there already*') {
                    $null = New-Item -ItemType Directory -Path (Join-Path $dir 'reload-answer') -Force
                    [IO.File]::WriteAllText((Join-Path $dir 'reload-answer\4100.json'), '{"id":"old","answer":"reload","at":"2020-01-01T00:00:00.000Z"}')
                }
                $spawns = $null
                if (Get-NvHas $In 'spawn') {
                    $run = Invoke-NvActRespawn $In $dir $op $args2
                    $r = $run.Result
                    $spawns = $run.Spawns
                }
                else { $r = Invoke-ChatOverlayActStep $op $args2 }
                $o = [ordered]@{
                    done    = [bool]$r.done
                    say     = (ConvertTo-NvActNorm @($r.say) $dir)
                    request = (ConvertTo-NvActNorm $r.request $dir)
                }
                $f = Get-NvActFiles $dir
                foreach ($k in $f.Keys) { $o[$k] = $f[$k] }
                if ($op -ceq 'startup') {
                    $s = Get-NvActStanding $dir
                    foreach ($k in $s.Keys) { $o[$k] = $s[$k] }
                }
                if (Get-NvHas $In 'spawn') {
                    $o['spawns'] = @($spawns)
                    $n = Get-NvActNative $dir
                    foreach ($k in $n.Keys) { $o[$k] = $n[$k] }
                }
                # the .NET text of a failed parse or cast differs by edition and
                # is not the host's own: kept up to it
                $o['log'] = @($script:NvActLog | ForEach-Object {
                        $t = [string]$_.text
                        $t = $t -replace '(?s)^(panel config: Exception calling "Parse" with "2" argument\(s\): ).*$', '$1<detail>'
                        $t = $t -replace '(?s)^(panel config: Cannot convert value ".*" to type "System\.Int32"\.) Error: .*$', '$1'
                        [ordered]@{ text = $t; always = [bool]$_.always }
                    })
                $o
            }
        })
}
