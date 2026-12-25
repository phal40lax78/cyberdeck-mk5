# tests/vectors/probe.ps1: native/vectors/probe.json.
# The lane's probe, as PowerShell answers it. Five sets, on input.set:
#
#   run        the real Invoke-ChatqProbe (src/queue.ps1) over three stand-ins:
#              Find-ChatqExe (the case's exe, or none), Invoke-ChatqProcess
#              (records {exe, args, workDir, setEnv, stdin, timeoutSec}, feeds
#              the run's lines to -OnLine - a stream fixture's, or lines of the
#              case's own - and returns {ExitCode, StdErr, Stopped, Pid}, or
#              throws as a CLI that will not start) and Invoke-ChatqCodexRpc
#              (the case's recorded result, or no answer, so the real
#              Get-ChatqCodexLiveLimit runs). A case scripts its runs in
#              order: a second is the retry without a model.
#   livelimit  the real Get-ChatqCodexLiveLimit on a recorded result.
#   limittext  the real ConvertFrom-ChatqLimitText.
#   find       the real Get-ChatqExePick, in a child PowerShell of this
#              edition, over a folder tree the case builds.
#   blocks     the real Get-ChatqClaudeBlock and Get-ChatqCodexBlock on a home
#              the case builds, file times set, Get-Date frozen.
#
# The run answer is a list over the zones UTC, India and SA Pacific (the
# Codex reset in prose is read in the local zone): {zone, utcOffsetMinutes,
# calls, result, threw, message}. calls is the stand-ins' record in call
# order: {op: find, provider}, {op: process, ...}, {op: rpc, method,
# codexHome, timeoutSec}. result has all ten fields, an absent Refused or
# NoTurn written false and Until a UTC `o` stamp or null. Where PowerShell
# throws, threw is true and message is the exception's: the native runner
# checks for an Err, not its text. Folders in a path are masked: <root>
# for the case's data folder, <home> for the PC's profile.
#
# The real captures: each file of
# tests/fixtures/probe/ the Tier 1 run (TESTING.md S69) kept is a set of run
# rows, "real: <file>", over its lines, stderr, exit code and stop, with no
# model, a chat model and a runModel. The rows hold the file's text, so the
# runners need no fixture folder. Kept so far: claude-allowed,
# claude-logged-out, claude-timeout and codex-logged-out. Not captured, so
# not here: claude-limited, claude-offline, codex-allowed, codex-offline and
# the two codex-appserver files (TESTING.md S69 says why); a row is added
# with each file.

$script:NvProbeT0 = '2026-10-15T09:00:00.0000000Z'
$script:NvProbeZones = @(
    @{ Id = 'UTC'; Off = 0 },
    @{ Id = 'India Standard Time'; Off = 330 },
    @{ Id = 'SA Pacific Standard Time'; Off = -300 }
)

function Get-NvProbeEpoch([double]$Seconds = 0) {
    # Unix seconds of the base stamp, $Seconds on
    $t = [datetime]::Parse($script:NvProbeT0, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
    return [int64]([DateTimeOffset]$t).ToUnixTimeSeconds() + [int64]$Seconds
}

function Get-NvProbeStampAt([double]$Seconds = 0) {
    $t = [datetime]::Parse($script:NvProbeT0, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
    return [datetime]::SpecifyKind($t.ToUniversalTime(), [System.DateTimeKind]::Utc).AddTicks([long]($Seconds * 10000000)).ToString('o')
}

function ConvertTo-NvProbeStamp($When) {
    if ($null -eq $When) { return $null }
    return [datetime]::SpecifyKind(([datetime]$When).ToUniversalTime(), [System.DateTimeKind]::Utc).ToString('o')
}

function Convert-NvProbePath($Path, [string]$Dir) {
    # a path as the rows write it: forward slashes, the case's folder as <root>, the profile as <home>
    if ($null -eq $Path -or $Path -eq '') { return $Path }
    $s = ([string]$Path).Replace('\', '/')
    $d = $Dir.Replace('\', '/').TrimEnd('/')
    $h = ([string]$HOME).Replace('\', '/').TrimEnd('/')
    if ($s.StartsWith($d, [StringComparison]::OrdinalIgnoreCase)) { return '<root>' + $s.Substring($d.Length) }
    if ($s.StartsWith($h, [StringComparison]::OrdinalIgnoreCase)) { return '<home>' + $s.Substring($h.Length) }
    return $s
}

function ConvertTo-NvProbeResult($R) {
    # an Invoke-ChatqProbe answer, all ten fields
    $o = [ordered]@{
        Allowed = [bool]$R.Allowed; Limited = [bool]$R.Limited; Overloaded = [bool]$R.Overloaded; Auth = [bool]$R.Auth
        Refused = [bool]($null -ne $R.PSObject.Properties['Refused'] -and $R.Refused)
        NoTurn = [bool]($null -ne $R.PSObject.Properties['NoTurn'] -and $R.NoTurn)
        Until = (ConvertTo-NvProbeStamp $R.Until); Type = $(if ($null -eq $R.Type) { $null } else { [string]$R.Type })
        Error = $(if ($null -eq $R.Error) { $null } else { [string]$R.Error }); Detail = $(if ($null -eq $R.Detail) { $null } else { [string]$R.Detail })
    }
    return $o
}

function Get-NvProbeLines($Run) {
    # a run's lines: a stream fixture's, or the case's own
    if (Get-NvHas $Run 'fixture') { return (Get-NvStreamStateFixture ([string]$Run.fixture)) }
    if (Get-NvHas $Run 'lines') { return @($Run.lines | ForEach-Object { [string]$_ }) }
    return @()
}

function Get-NvProbeCapture([string]$Name) {
    # a file of tests/fixtures/probe/: {provider, lines, stderr, exitCode, [stopped]}
    $path = Join-Path (Join-Path (Join-Path $here 'fixtures') 'probe') "$Name.json"
    $d = [IO.File]::ReadAllText($path, (New-Object System.Text.UTF8Encoding $false)) | ConvertFrom-Json
    return [pscustomobject]@{
        Provider = [string]$d.provider; Lines = @($d.lines | ForEach-Object { [string]$_ }); StdErr = [string]$d.stderr
        ExitCode = [int]$d.exitCode; Stopped = $(if ($null -ne $d.PSObject.Properties['stopped']) { [string]$d.stopped } else { '' })
    }
}

function Test-NvProbeHarness([string]$Message) {
    return ($Message -like 'HARNESS:*')
}

# --- run -----------------------------------------------------------------------
function Invoke-NvProbeRunVariant {
    param($In, [string]$Dir, [string]$Zone, [int]$Off)
    $probeRun = @{
        Calls = (New-Object System.Collections.Generic.List[object]); Procs = (New-Object 'System.Collections.Generic.Queue[object]')
        Dir = $Dir; Exe = $(if ((Get-NvHas $In 'exe') -and $null -ne $In.exe) { [string]$In.exe } else { $null })
        Rpc = $(if (Get-NvHas $In 'rpc') { $In.rpc } else { $null })
    }
    foreach ($r in @($In.runs)) { $probeRun.Procs.Enqueue($r) }

    function Find-ChatqExe {
        param([string]$Provider)
        $probeRun.Calls.Add([ordered]@{ op = 'find'; provider = $Provider })
        return $probeRun.Exe
    }
    function Invoke-ChatqProcess {
        param([string]$Exe, [string[]]$ArgList, [string]$WorkDir, [string]$StdIn, [hashtable]$SetEnv, [string]$LogPath, [scriptblock]$OnLine, [scriptblock]$OnTick, [int]$TimeoutSec = 14400)
        $env2 = [ordered]@{}
        foreach ($k in @($SetEnv.Keys | Sort-Object)) { $env2[[string]$k] = $SetEnv[$k] }
        $probeRun.Calls.Add([ordered]@{ op = 'process'; exe = (Convert-NvProbePath $Exe $probeRun.Dir); args = @($ArgList); workDir = (Convert-NvProbePath $WorkDir $probeRun.Dir); setEnv = $env2; stdin = $StdIn; timeoutSec = $TimeoutSec })
        if ($probeRun.Procs.Count -eq 0) { throw 'HARNESS: the process script ran out: the code ran the CLI once more than the case says' }
        $p = $probeRun.Procs.Dequeue()
        if (Get-NvHas $p 'throw') { throw [string]$p.throw }
        foreach ($l in @(Get-NvProbeLines $p)) { if ($OnLine) { & $OnLine $l } }
        return [pscustomobject]@{
            ExitCode = $(if (Get-NvHas $p 'exitCode') { [int]$p.exitCode } else { 0 }); StdErr = $(if (Get-NvHas $p 'stderr') { [string]$p.stderr } else { '' })
            Stopped = $(if (Get-NvHas $p 'stopped') { $p.stopped } else { $null }); Pid = 4242
        }
    }
    function Invoke-ChatqCodexRpc {
        param([string]$Method, $Params, [object[]]$Calls, [string]$CodexHome = $script:ChatCodexHome, [switch]$Experimental, [int]$TimeoutSec = 15)
        $probeRun.Calls.Add([ordered]@{ op = 'rpc'; method = $Method; codexHome = (Convert-NvProbePath $CodexHome $probeRun.Dir); timeoutSec = $TimeoutSec })
        $q = $probeRun.Rpc
        if ($null -ne $q -and (Get-NvHas $q 'throw')) { throw [string]$q.throw }
        if ($null -eq $q -or -not (Get-NvHas $q 'result')) { return [pscustomobject]@{ Ok = $false; Why = 'no codex CLI'; Results = @(); Errors = @() } }
        return [pscustomobject]@{ Ok = $true; Why = $null; Results = @($q.result); Errors = @($null) }
    }

    $job = [ordered]@{ id = 'j1'; seq = 1; title = 'chat 1' }
    if (Get-NvHas $In 'provider') { $job['provider'] = $In.provider }
    $j = if (Get-NvHas $In 'job') { $In.job } else { $null }
    foreach ($k in 'model', 'runModel', 'home') { if ($j -and (Get-NvHas $j $k)) { $job[$k] = $j.$k } }
    if ($j -and (Get-NvHas $j 'cwd')) {
        if ($j.cwd -ceq 'real') { $cwd = Join-Path $Dir 'cwd'; $null = New-Item -ItemType Directory -Path $cwd -Force; $job['cwd'] = $cwd }
        else { $job['cwd'] = Join-Path $Dir 'nowhere' }
    }
    $prov = $(if (Get-NvHas $In 'provider') { $In.provider } else { $null })

    $out = [ordered]@{ zone = $Zone; utcOffsetMinutes = $Off; calls = $null; result = $null; threw = $false; message = $null }
    $box = @{ result = $null; threw = $false; message = $null }
    Use-NvClock $script:NvProbeT0 {
        try { $box.result = ConvertTo-NvProbeResult (Invoke-ChatqProbe $prov ([pscustomobject]$job)) }
        catch {
            if (Test-NvProbeHarness $_.Exception.Message) { throw }
            $box.threw = $true; $box.message = $_.Exception.Message
        }
    }
    $out['calls'] = @($probeRun.Calls.ToArray())
    $out['result'] = $box.result
    $out['threw'] = $box.threw
    $out['message'] = $box.message
    return $out
}

function Get-NvProbeRun($In, [string]$Name) {
    $dir = Enter-NvData $Name
    $all = New-Object System.Collections.Generic.List[object]
    foreach ($z in $script:NvProbeZones) {
        $all.Add((Use-NvCulture 'en-US' { Use-NvTimeZone $z.Id { Invoke-NvProbeRunVariant $In $dir $z.Id $z.Off } }))
    }
    return $all.ToArray()
}

# --- livelimit -----------------------------------------------------------------
function Get-NvProbeLive($In, [string]$Name) {
    $dir = Enter-NvData $Name
    $probeRun = @{ Rpc = $(if (Get-NvHas $In 'rpc') { $In.rpc } else { $null }); Dir = $dir }
    function Invoke-ChatqCodexRpc {
        param([string]$Method, $Params, [object[]]$Calls, [string]$CodexHome = $script:ChatCodexHome, [switch]$Experimental, [int]$TimeoutSec = 15)
        $q = $probeRun.Rpc
        if ($null -ne $q -and (Get-NvHas $q 'throw')) { throw [string]$q.throw }
        if ($null -eq $q -or -not (Get-NvHas $q 'result')) { return [pscustomobject]@{ Ok = $false; Why = 'timed out'; Results = @(); Errors = @() } }
        return [pscustomobject]@{ Ok = $true; Why = $null; Results = @($q.result); Errors = @($null) }
    }
    $box = @{ result = $null; threw = $false; message = $null }
    Use-NvCulture 'en-US' { Use-NvTimeZone 'India Standard Time' { Use-NvClock $script:NvProbeT0 {
                try {
                    $r = Get-ChatqCodexLiveLimit 'C:/codex-home'
                    $box.result = $(if ($null -eq $r) { $null } else { ConvertTo-NvProbeResult $r })
                }
                catch { $box.threw = $true; $box.message = $_.Exception.Message }
            } } }
    return [ordered]@{ result = $box.result; threw = $box.threw; message = $box.message }
}

# --- limittext -----------------------------------------------------------------
function Get-NvProbeText($In) {
    $all = New-Object System.Collections.Generic.List[object]
    foreach ($z in $script:NvProbeZones) {
        $v = Use-NvCulture 'en-US' { Use-NvTimeZone $z.Id { Use-NvClock $script:NvProbeT0 {
                    $o = [ordered]@{ zone = $z.Id; utcOffsetMinutes = $z.Off; kind = 'none'; at = $null; wall = $null; today = $null; threw = $false; message = $null }
                    try {
                        $d = ConvertFrom-ChatqLimitText ([string]$In.text)
                        if ($null -ne $d) {
                            if ($In.timeOnly) {
                                # TryParse takes the date from the real clock: only the wall time can be pinned
                                $o['kind'] = 'time'; $o['wall'] = ([datetime]$d).ToString('HH:mm', [System.Globalization.CultureInfo]::InvariantCulture)
                                $o['today'] = (([datetime]$d).Date -eq [datetime]::Today)
                            }
                            else { $o['kind'] = 'instant'; $o['at'] = ConvertTo-NvProbeStamp $d }
                        }
                    }
                    catch { $o['threw'] = $true; $o['message'] = $_.Exception.Message }
                    $o
                } } }
        $all.Add($v)
    }
    return $all.ToArray()
}

# --- find ----------------------------------------------------------------------
function Get-NvProbeFind($In, [string]$Name) {
    $dir = Enter-NvData $Name
    $dirS = $dir.Replace('\', '/').TrimEnd('/')
    foreach ($f in @($In.files)) {
        $p = Join-Path $dir ([string]$f)
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
        [IO.File]::WriteAllBytes($p, [byte[]]@())
    }
    foreach ($d in @($In.dirs)) { $null = New-Item -ItemType Directory -Path (Join-Path $dir ([string]$d)) -Force }
    $fill = { param($s) ([string]$s).Replace('{root}', $dir) }
    $psPath = Join-Path $dir 'child.ps1'
    $src = Join-Path $root 'src\queue.ps1'
    # the real functions, lifted from queue.ps1 whole, in a child with none of this process's seams
    $child = @'
param([string]$Src, [string]$Provider)
$t = $null; $e = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile($Src, [ref]$t, [ref]$e)
foreach ($f in $ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -in 'Get-ChatqExePick', 'Find-ChatqBundledExe' }, $true)) { Invoke-Expression $f.Extent.Text }
# Get-ChatField, and the provider table the pick reads its names from
$ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path (Split-Path $Src) 'live-chats.ps1'), [ref]$t, [ref]$e)
foreach ($f in $ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Get-ChatField' }, $true)) { Invoke-Expression $f.Extent.Text }
$script:ChatClaudeHome = $script:ChatCodexHome = $script:ChatCodeUser = $script:ChatGeminiHome = $script:ChatAgyHome = $HOME
# the table's roots are joined as it is read: a home for each it names
$script:ChatCopilotCliHome = $HOME
$ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path (Split-Path $Src) 'providers.ps1'), [ref]$t, [ref]$e)
foreach ($a in $ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -eq '$script:ChatProviders' }, $true)) { Invoke-Expression $a.Extent.Text }
$script:ChatqIsWindows = $true
$script:ChatqExtHomeSeam = $null
$script:ChatClaudeHome = if ($env:CLAUDE_CONFIG_DIR) { $env:CLAUDE_CONFIG_DIR } else { Join-Path $HOME '.claude' }
$r = Get-ChatqExePick $Provider
if ($r) { 'PICK|' + $r.Path + '|' + $r.From } else { 'NONE' }
'@
    [IO.File]::WriteAllText($psPath, $child, $script:NvUtf8)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = (Get-Process -Id $PID).Path
    $psi.Arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$psPath`" `"$src`" $($In.provider)"
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.WorkingDirectory = $dir
    $ev = $psi.EnvironmentVariables
    foreach ($k in @($ev.Keys)) { if ($k -match '^(CHATQ_.*|CLAUDE_CONFIG_DIR|CODEX_HOME|USERPROFILE|HOMEDRIVE|HOMEPATH|PATH|PATHEXT|FAKE_.*)$') { $ev.Remove($k) } }
    $ev['USERPROFILE'] = Join-Path $dir ([string]$In.profile)
    if (Get-NvHas $In 'homeTree') {
        $second = Join-Path $dir ([string]$In.homeTree)
        $ev['HOMEDRIVE'] = [IO.Path]::GetPathRoot($second).TrimEnd('\')
        $ev['HOMEPATH'] = $second.Substring($ev['HOMEDRIVE'].Length)
    }
    $ev['PATH'] = (@($In.path | ForEach-Object { Join-Path $dir ([string]$_) }) -join ';')
    $ev['PATHEXT'] = $(if (Get-NvHas $In 'pathext') { [string]$In.pathext } else { '.COM;.EXE;.BAT;.CMD' })
    if (Get-NvHas $In 'configDir') { $ev['CLAUDE_CONFIG_DIR'] = Join-Path $dir ([string]$In.configDir) }
    if (Get-NvHas $In 'override') { foreach ($p in $In.override.PSObject.Properties) { $ev[$p.Name] = (& $fill $p.Value) } }
    $proc = [System.Diagnostics.Process]::Start($psi)
    # both at once: read one after the other, a child that fills the second
    # pipe waits for a reader that never comes
    $outTask = $proc.StandardOutput.ReadToEndAsync()
    $errTask = $proc.StandardError.ReadToEndAsync()
    if (-not $proc.WaitForExit(120000)) { try { $proc.Kill() } catch {}; throw 'HARNESS: the child gave no answer in 120 s' }
    $stdout = $outTask.Result
    $stderr = $errTask.Result
    $line = @($stdout -split "`r?`n" | Where-Object { $_ })[-1]
    if (-not $line) { throw "HARNESS: the child gave no answer: $stderr" }
    if ($line -eq 'NONE') { return [ordered]@{ Path = $null; From = $null } }
    $bits = $line -split '\|'
    if ($bits[0] -ne 'PICK') { throw "HARNESS: the child gave '$line': $stderr" }
    return [ordered]@{ Path = (Convert-NvProbePath $bits[1] $dir); From = $bits[2] }
}

# --- blocks --------------------------------------------------------------------
function Get-NvProbeBlock($In, [string]$Name) {
    $dir = Enter-NvData $Name
    $homeDir = Join-Path $dir 'home'
    $null = New-Item -ItemType Directory -Path $homeDir -Force
    foreach ($f in @($In.files)) {
        $p = Join-Path $homeDir ([string]$f.rel)
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
        [IO.File]::WriteAllText($p, [string]$f.text, $script:NvUtf8)
        $when = [datetime]::Parse((Get-NvProbeStampAt (-1 * [double]$f.ageSeconds)), $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
        [IO.File]::SetLastWriteTimeUtc($p, $when)
    }
    $box = @{ result = $null; threw = $false; message = $null }
    Use-NvCulture 'en-US' { Use-NvTimeZone 'India Standard Time' { Use-NvClock $script:NvProbeT0 {
                try {
                    $r = if ($In.provider -ceq 'codex') { Get-ChatqCodexBlock $homeDir } else { Get-ChatqClaudeBlock $homeDir }
                    if ($null -ne $r) {
                        $box.result = [ordered]@{
                            Until = (ConvertTo-NvProbeStamp $r.Until); Type = $(if ($null -eq $r.Type) { $null } else { [string]$r.Type }); Source = $r.Source
                            At = $(if ($null -ne $r.PSObject.Properties['At']) { ConvertTo-NvProbeStamp $r.At } else { $null })
                        }
                    }
                }
                catch { $box.threw = $true; $box.message = $_.Exception.Message }
            } } }
    return [ordered]@{ result = $box.result; threw = $box.threw; message = $box.message }
}

# --- case builders ---------------------------------------------------------------
function New-NvProbeRunScript {
    param([string]$Fixture, [string[]]$Lines, [int]$ExitCode = 0, [string]$StdErr = '', [string]$Stopped = '', [string]$Throw = '')
    $r = [ordered]@{}
    if ($Throw) { $r['throw'] = $Throw; return $r }
    if ($Fixture) { $r['fixture'] = $Fixture }
    if ($PSBoundParameters.ContainsKey('Lines')) { $r['lines'] = @($Lines) }
    if ($ExitCode) { $r['exitCode'] = $ExitCode }
    if ($StdErr) { $r['stderr'] = $StdErr }
    if ($Stopped) { $r['stopped'] = $Stopped }
    return $r
}

function New-NvProbeRunCase {
    # a run case: the provider's own exe unless -Exe says, two scripted runs unless -Runs
    param([string]$Name, $Provider, [object[]]$Runs, $Job = $null, $Exe = 'default', $Rpc = $null, [switch]$NoExe)
    $in = [ordered]@{ set = 'run'; provider = $Provider }
    if ($NoExe) { $in['exe'] = $null }
    elseif ($Exe -ne 'default') { $in['exe'] = $Exe }
    else { $in['exe'] = $(if ($Provider -ceq 'codex') { 'C:/cli/codex.exe' } else { 'C:/cli/claude.exe' }) }
    if ($null -ne $Job) { $in['job'] = $Job }
    if ($null -ne $Rpc) { $in['rpc'] = $Rpc }
    $in['runs'] = @($Runs)
    return [ordered]@{ name = "run: $Name"; input = $in }
}

function New-NvProbeWindow {
    # one window of account/rateLimits/read's answer
    param($Pct, $Mins, $ResetsIn, [switch]$Snake)
    $w = [ordered]@{}
    $w[$(if ($Snake) { 'used_percent' } else { 'usedPercent' })] = $Pct
    if ($null -ne $Mins) { $w[$(if ($Snake) { 'window_minutes' } else { 'windowDurationMins' })] = $Mins }
    if ($null -ne $ResetsIn) { $w[$(if ($Snake) { 'resets_at' } else { 'resetsAt' })] = $ResetsIn }
    return $w
}

function New-NvProbeSnap {
    param($Primary = $null, $Secondary = $null, $Plan = 'plus', $Reached = $null, $Credits = $null)
    $s = [ordered]@{ limitId = 'codex'; primary = $Primary; secondary = $Secondary; planType = $Plan; rateLimitReachedType = $Reached }
    if ($null -ne $Credits) { $s['credits'] = $Credits }
    return $s
}

function New-NvProbeReply {
    param($Snap, $Allowed = $null, $ByLimit = $null)
    $r = [ordered]@{}
    if ($null -ne $Allowed) { $r['ordinaryUsageAllowed'] = $Allowed }
    $r['rateLimits'] = $Snap
    if ($null -ne $ByLimit) { $r['rateLimitsByLimitId'] = [ordered]@{ codex = $ByLimit } }
    return $r
}

function New-NvProbeLiveCase([string]$Name, $Rpc) {
    $in = [ordered]@{ set = 'livelimit' }
    if ($null -ne $Rpc) { $in['rpc'] = $Rpc }
    return [ordered]@{ name = "livelimit: $Name"; input = $in }
}

function New-NvProbeTextCase([string]$Name, [string]$Text, [bool]$Grammar = $false, [bool]$TimeOnly = $false) {
    return [ordered]@{ name = "limittext: $Name"; input = [ordered]@{ set = 'limittext'; text = $Text; grammar = $Grammar; timeOnly = $TimeOnly } }
}

function New-NvProbeFindCase {
    param([string]$Name, [string]$Provider = 'claude', [string[]]$Files = @(), [string[]]$Path = @(), [string]$Pathext = '', $Override = $null, [string]$ConfigDir = '', [string]$HomeTree = '', [string[]]$Dirs = @())
    $in = [ordered]@{ set = 'find'; provider = $Provider; profile = 'u'; files = @($Files); dirs = @(@('u') + $Dirs); path = @($Path) }
    if ($Pathext) { $in['pathext'] = $Pathext }
    if ($ConfigDir) { $in['configDir'] = $ConfigDir }
    if ($HomeTree) { $in['homeTree'] = $HomeTree }
    if ($null -ne $Override) { $in['override'] = $Override }
    return [ordered]@{ name = "find: $Name"; input = $in }
}

function New-NvProbeFile([string]$Rel, [string]$Text, [double]$AgeSeconds = 60) {
    return [ordered]@{ rel = $Rel; text = $Text; ageSeconds = $AgeSeconds }
}

function New-NvProbeBlockCase([string]$Name, [string]$Provider, [object[]]$Files = @()) {
    return [ordered]@{ name = "blocks: $Name"; input = [ordered]@{ set = 'blocks'; provider = $Provider; files = @($Files) } }
}

function New-NvProbeClaudeRecord {
    # a transcript line holding a quotaLimits record
    param([double]$ResetsIn, $Type = 'five_hour', [string]$Status = 'rejected', $At = -600, [switch]$NoTimestamp, $RawResets = $null)
    $ts = if ($NoTimestamp) { '' } else { '"timestamp":"' + (Get-NvProbeStampAt $At) + '",' }
    $rs = if ($null -ne $RawResets) { [string]$RawResets } else { [string](Get-NvProbeEpoch $ResetsIn) }
    $ty = if ($null -ne $Type) { ',"rateLimitType":"' + $Type + '"' } else { '' }
    return '{"type":"system",' + $ts + '"quotaLimits":{"status":"' + $Status + '","resetsAt":' + $rs + $ty + '}}'
}

function New-NvProbeCodexRecord {
    param($Primary = $null, $Secondary = $null, [double]$At = -600, [switch]$NoLimits)
    $win = { param($w) if ($null -eq $w) { 'null' } else { '{"used_percent":' + $w[0] + ',"window_minutes":' + $w[1] + ',"resets_at":' + $w[2] + '}' } }
    $rl = if ($NoLimits) { '{"limit_id":"codex","primary":null,"secondary":null,"plan_type":"plus","rate_limit_reached_type":null}' }
    else { '{"limit_id":"codex","primary":' + (& $win $Primary) + ',"secondary":' + (& $win $Secondary) + ',"plan_type":"plus","rate_limit_reached_type":null}' }
    return '{"timestamp":"' + (Get-NvProbeStampAt $At) + '","type":"event_msg","payload":{"type":"token_count","rate_limits":' + $rl + '}}'
}

function New-NvProbeUsageCache {
    param([double]$FetchedAgo = 1200, [object[]]$Limits, $RawFetched = $null)
    $fetched = if ($null -ne $RawFetched) { [string]$RawFetched } else { [string]((Get-NvProbeEpoch (-$FetchedAgo)) * 1000) }
    return '{"numStartups":3,"cachedUsageUtilization":{"fetchedAtMs":' + $fetched + ',"utilization":{"limits":[' + ($Limits -join ',') + ']}},"other":1}'
}

function New-NvProbeUsageLimit {
    param([string]$Kind = 'session', $Percent = 100, [double]$ResetsIn = 3600, [string]$Scope = '')
    $sc = if ($Scope) { ',"scope":{"model":{"display_name":"' + $Scope + '"}}' } else { ',"scope":null' }
    return '{"kind":"' + $Kind + '","percent":' + $Percent + ',"resets_at":"' + (Get-NvProbeStampAt $ResetsIn) + '"' + $sc + '}'
}

Register-NvVector -Name 'probe' -About 'The lane''s probe as PowerShell answers it. set run: the real Invoke-ChatqProbe (src/queue.ps1) with Find-ChatqExe, Invoke-ChatqProcess and Invoke-ChatqCodexRpc stood in for, over the stream fixtures and lines of its own, under UTC, India and SA Pacific: the calls made and all ten fields of the result, or threw and the message. set livelimit: the real Get-ChatqCodexLiveLimit on a recorded account/rateLimits/read answer. set limittext: the real ConvertFrom-ChatqLimitText (grammar marks a shape the native grammar reads; timeOnly pins the wall time only). set find: the real Get-ChatqExePick in a child PowerShell over a folder tree (the root masked). set blocks: the real Get-ChatqClaudeBlock and Get-ChatqCodexBlock on a home the case builds, file times set and Get-Date frozen. set run also holds the rows of tests/fixtures/probe/ (real captures at S69) as the run rows named real: <file>.' -Cases {
    $T = { param([double]$S) Get-NvProbeEpoch $S }

    # --- run: each stream fixture, with no model, a chat model and a runModel ---------
    $claudeFx = @(
        @('rejected', 1), @('weekly-synthetic', 1), @('legacy', 1), @('overloaded', 1), @('auth', 1), @('auth-403', 1), @('network', 1), @('error', 1), @('noresult', 1),
        @('overage-success', 0), @('maxturns', 0), @('asks', 0), @('denied', 0), @('plan', 0), @('watch-claude', 0)
    )
    $codexFx = @(
        @('codex-limit', 1), @('codex-overload', 1), @('codex-capacity', 1), @('codex-5xx', 1), @('codex-auth', 1), @('codex-network', 1), @('codex-badrequest', 1),
        @('codex-done', 0), @('codex-retry-done', 0), @('watch-codex', 0)
    )
    foreach ($set in @(@('claude', $claudeFx), @('codex', $codexFx))) {
        foreach ($fx in $set[1]) {
            $runs = @((New-NvProbeRunScript -Fixture $fx[0] -ExitCode $fx[1]), (New-NvProbeRunScript -Fixture $fx[0] -ExitCode $fx[1]))
            New-NvProbeRunCase "$($fx[0]) ($($set[0]))" $set[0] $runs
            New-NvProbeRunCase "$($fx[0]) ($($set[0])), a chat model" $set[0] $runs ([ordered]@{ model = 'opus' })
            New-NvProbeRunCase "$($fx[0]) ($($set[0])), a runModel" $set[0] $runs ([ordered]@{ model = 'opus'; runModel = 'haiku' })
        }
    }

    # --- run: stderr and the exit code decide what the stream cannot ---
    $cxErr = { param($stderr, $exit = 1) @((New-NvProbeRunScript -Fixture 'codex-badrequest' -ExitCode $exit -StdErr $stderr), (New-NvProbeRunScript -Fixture 'codex-badrequest' -ExitCode $exit -StdErr $stderr)) }
    New-NvProbeRunCase 'codex, a usage limit on stderr only' 'codex' @((New-NvProbeRunScript -Lines @('{"type":"thread.started","thread_id":"t"}', '{"type":"turn.started"}') -ExitCode 1 -StdErr 'ERROR: You have hit your usage limit. try again at Sep 21st, 2026 8:37 AM.'))
    New-NvProbeRunCase 'codex, its own 503 line on stderr' 'codex' @((New-NvProbeRunScript -Lines @('{"type":"turn.started"}') -ExitCode 1 -StdErr "WARN models refresh got unexpected status 503`nError: 503 Service Unavailable"))
    New-NvProbeRunCase 'codex, a 503 only in log noise' 'codex' @((New-NvProbeRunScript -Lines @('{"type":"turn.started"}') -ExitCode 1 -StdErr 'WARN models refresh got unexpected status 503'), (New-NvProbeRunScript -Lines @('{"type":"turn.started"}') -ExitCode 1 -StdErr 'WARN models refresh got unexpected status 503')) ([ordered]@{ model = 'gpt-5' })
    New-NvProbeRunCase 'codex, a refused login on stderr' 'codex' @((New-NvProbeRunScript -Lines @('{"type":"turn.started"}') -ExitCode 1 -StdErr 'Error: 401 Unauthorized - token_expired'))
    New-NvProbeRunCase 'claude, no output and an exit code' 'claude' @((New-NvProbeRunScript -Lines @() -ExitCode 3 -StdErr 'boom'), (New-NvProbeRunScript -Lines @() -ExitCode 3 -StdErr 'boom'))
    New-NvProbeRunCase 'claude, no output with a model: retried, still failed' 'claude' @((New-NvProbeRunScript -Lines @() -ExitCode 3), (New-NvProbeRunScript -Lines @() -ExitCode 3)) ([ordered]@{ model = 'opus' })
    New-NvProbeRunCase 'claude, the model is lost: the retry without it is allowed' 'claude' @((New-NvProbeRunScript -Fixture 'error' -ExitCode 1), (New-NvProbeRunScript -Fixture 'overage-success')) ([ordered]@{ model = 'claude-old-1' })
    New-NvProbeRunCase 'claude, the retry meets a limit' 'claude' @((New-NvProbeRunScript -Fixture 'error' -ExitCode 1), (New-NvProbeRunScript -Fixture 'rejected' -ExitCode 1)) ([ordered]@{ model = 'claude-old-1' })
    New-NvProbeRunCase 'codex, the model is lost: the retry without it is allowed' 'codex' @((New-NvProbeRunScript -Fixture 'codex-badrequest' -ExitCode 1), (New-NvProbeRunScript -Fixture 'codex-done')) ([ordered]@{ model = 'gpt-gone' })
    New-NvProbeRunCase 'claude, a runModel is never retried without it' 'claude' @((New-NvProbeRunScript -Fixture 'error' -ExitCode 1), (New-NvProbeRunScript -Fixture 'overage-success')) ([ordered]@{ model = 'opus'; runModel = 'claude-old-1' })

    # --- run: a null provider is the claude probe; none found ---
    New-NvProbeRunCase 'a null provider with a CLI' $null @((New-NvProbeRunScript -Fixture 'overage-success'), (New-NvProbeRunScript -Fixture 'overage-success')) ([ordered]@{ model = 'opus' }) 'C:/cli/claude.exe'
    New-NvProbeRunCase 'a null provider, no CLI' $null @() -NoExe
    New-NvProbeRunCase 'a null provider with a home' $null @((New-NvProbeRunScript -Fixture 'auth' -ExitCode 1)) ([ordered]@{ home = 'C:/h/acct' }) 'C:/cli/claude.exe'
    New-NvProbeRunCase 'claude, no CLI' 'claude' @() -NoExe
    New-NvProbeRunCase 'codex, no CLI' 'codex' @() -NoExe
    # agy: nothing to ask first, so no CLI is looked for and no process starts
    New-NvProbeRunCase 'antigravity, allowed with no question asked' 'antigravity' @()
    New-NvProbeRunCase 'antigravity, no CLI: still allowed, none is looked for' 'antigravity' @() -NoExe
    New-NvProbeRunCase 'copilotcli, allowed with no question asked' 'copilotcli' @()
    New-NvProbeRunCase 'copilotcli, no CLI: still allowed, none is looked for' 'copilotcli' @() -NoExe
    New-NvProbeRunCase 'antigravity, in capitals' 'Antigravity' @()
    New-NvProbeRunCase 'antigravity, with the chat''s model' 'antigravity' @() ([ordered]@{ model = 'gemini-3-pro'; runModel = 'gemini-3-flash' })
    New-NvProbeRunCase 'antigravity, with a home and a folder that is there' 'antigravity' @() ([ordered]@{ home = 'C:/h/acct'; cwd = 'real' })
    # a provider nothing can run: failed closed, never allowed
    New-NvProbeRunCase 'gemini, a CLI exists: no probe for it' 'gemini' @()
    New-NvProbeRunCase 'gemini, no CLI' 'gemini' @() -NoExe
    New-NvProbeRunCase 'a provider of nothing, with a CLI' '' @()
    New-NvProbeRunCase 'a provider in capitals is the same provider' 'CLAUDE' @((New-NvProbeRunScript -Fixture 'overage-success'), (New-NvProbeRunScript -Fixture 'overage-success')) ([ordered]@{ model = 'opus' })
    New-NvProbeRunCase 'claude, a CLI that does not start' 'claude' @((New-NvProbeRunScript -Throw 'the CLI did not start'))
    New-NvProbeRunCase 'codex, a CLI that does not start' 'codex' @((New-NvProbeRunScript -Throw 'the CLI did not start'))
    New-NvProbeRunCase 'claude, the retry does not start' 'claude' @((New-NvProbeRunScript -Fixture 'error' -ExitCode 1), (New-NvProbeRunScript -Throw 'the CLI did not start')) ([ordered]@{ model = 'opus' })

    # --- run: homes and the folder the CLI runs in ---
    foreach ($p in 'claude', 'codex') {
        $fx = $(if ($p -ceq 'codex') { 'codex-done' } else { 'overage-success' })
        $runs = @((New-NvProbeRunScript -Fixture $fx), (New-NvProbeRunScript -Fixture $fx))
        New-NvProbeRunCase "a home set ($p)" $p $runs ([ordered]@{ home = 'C:/h/acct b' })
        New-NvProbeRunCase "a home empty ($p)" $p $runs ([ordered]@{ home = '' })
        New-NvProbeRunCase "a real cwd ($p)" $p $runs ([ordered]@{ cwd = 'real' })
        New-NvProbeRunCase "a missing cwd falls to the data folder ($p)" $p $runs ([ordered]@{ cwd = 'missing' })
    }

    # --- run: timeouts ---
    New-NvProbeRunCase 'claude, a timeout with a good result' 'claude' @((New-NvProbeRunScript -Fixture 'overage-success' -Stopped 'timeout'), (New-NvProbeRunScript -Fixture 'overage-success' -Stopped 'timeout')) ([ordered]@{ model = 'opus' })
    New-NvProbeRunCase 'claude, a timeout with nothing' 'claude' @((New-NvProbeRunScript -Lines @() -Stopped 'timeout' -ExitCode 1), (New-NvProbeRunScript -Lines @() -Stopped 'timeout' -ExitCode 1))
    New-NvProbeRunCase 'codex, a timeout after a finished turn' 'codex' @((New-NvProbeRunScript -Fixture 'codex-done' -Stopped 'timeout'), (New-NvProbeRunScript -Fixture 'codex-done' -Stopped 'timeout')) ([ordered]@{ model = 'gpt-5' })
    New-NvProbeRunCase 'codex, a timeout with nothing' 'codex' @((New-NvProbeRunScript -Lines @() -Stopped 'timeout' -ExitCode 1))
    New-NvProbeRunCase 'claude, a timeout on a limit' 'claude' @((New-NvProbeRunScript -Fixture 'rejected' -Stopped 'timeout'))

    # --- run: the cmd.exe refusal ---
    $ok = @((New-NvProbeRunScript -Fixture 'overage-success'), (New-NvProbeRunScript -Fixture 'overage-success'))
    New-NvProbeRunCase 'cmd: a chat model with a quote is asked again with none' 'claude' $ok ([ordered]@{ model = 'x"y' }) 'C:/cli/claude.cmd'
    New-NvProbeRunCase 'cmd: a runModel with a quote is refused' 'claude' $ok ([ordered]@{ runModel = 'x"y' }) 'C:/cli/claude.cmd'
    New-NvProbeRunCase 'cmd: a chat model and a runModel, the runModel with a quote' 'claude' $ok ([ordered]@{ model = 'opus'; runModel = 'x"y' }) 'C:/cli/claude.cmd'
    New-NvProbeRunCase 'cmd: a chat model with a quote, a runModel without' 'claude' $ok ([ordered]@{ model = 'x"y'; runModel = 'haiku' }) 'C:/cli/claude.cmd'
    New-NvProbeRunCase 'cmd: a %name% model' 'claude' $ok ([ordered]@{ runModel = '%PATH%' }) 'C:/cli/claude.cmd'
    New-NvProbeRunCase 'cmd: a lone percent goes' 'claude' $ok ([ordered]@{ runModel = '100%' }) 'C:/cli/claude.cmd'
    New-NvProbeRunCase 'cmd: a line break' 'claude' $ok ([ordered]@{ runModel = "a`nb" }) 'C:/cli/claude.cmd'
    New-NvProbeRunCase 'cmd: a long model is cut in the reason' 'claude' $ok ([ordered]@{ runModel = ('m"' + ('z' * 90)) }) 'C:/cli/claude.cmd'
    New-NvProbeRunCase 'cmd: a .bat' 'claude' $ok ([ordered]@{ runModel = 'x"y' }) 'C:/cli/claude.bat'
    New-NvProbeRunCase 'cmd: an .exe takes the quote' 'claude' $ok ([ordered]@{ runModel = 'x"y' }) 'C:/cli/claude.exe'
    New-NvProbeRunCase 'cmd: codex with a quote in the chat model' 'codex' @((New-NvProbeRunScript -Fixture 'codex-done'), (New-NvProbeRunScript -Fixture 'codex-done')) ([ordered]@{ model = 'x"y' }) 'C:/cli/codex.cmd'
    New-NvProbeRunCase 'cmd: codex with a quote in the runModel' 'codex' @((New-NvProbeRunScript -Fixture 'codex-done')) ([ordered]@{ runModel = 'x"y' }) 'C:/cli/codex.cmd'
    New-NvProbeRunCase 'cmd: a .cmd with a plain model' 'claude' $ok ([ordered]@{ model = 'opus' }) 'C:/cli/claude.cmd'

    # --- run: Codex's live limit ---
    $full = New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 100 300 (& $T 3600)))
    $under = New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 40 300 (& $T 3600)))
    $cxRuns = @((New-NvProbeRunScript -Fixture 'codex-done'), (New-NvProbeRunScript -Fixture 'codex-done'))
    New-NvProbeRunCase 'live limit answers: no process' 'codex' $cxRuns ([ordered]@{ model = 'gpt-5' }) -Rpc ([ordered]@{ result = $full })
    New-NvProbeRunCase 'live limit answers, with a home' 'codex' $cxRuns ([ordered]@{ home = 'C:/h/acct b' }) -Rpc ([ordered]@{ result = $full })
    New-NvProbeRunCase 'live limit answers on a .cmd with a quote in the runModel' 'codex' $cxRuns ([ordered]@{ runModel = 'x"y' }) 'C:/cli/codex.cmd' ([ordered]@{ result = $full })
    New-NvProbeRunCase 'live limit does not answer: the exec probe' 'codex' $cxRuns ([ordered]@{ model = 'gpt-5' }) -Rpc ([ordered]@{ result = $under })
    New-NvProbeRunCase 'live limit has no answer at all: the exec probe' 'codex' $cxRuns
    New-NvProbeRunCase 'live limit is asked once, not again on the retry' 'codex' @((New-NvProbeRunScript -Fixture 'codex-badrequest' -ExitCode 1), (New-NvProbeRunScript -Fixture 'codex-done')) ([ordered]@{ model = 'gpt-gone' }) -Rpc ([ordered]@{ result = $under })
    New-NvProbeRunCase 'live limit throws on a reply it cannot read' 'codex' $cxRuns -Rpc ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 'x' 300 (& $T 3600)))) })
    New-NvProbeRunCase 'live limit: the rpc itself throws' 'codex' $cxRuns -Rpc ([ordered]@{ throw = 'the pipe broke' })
    New-NvProbeRunCase 'live limit is not asked of a claude lane' 'claude' $ok -Rpc ([ordered]@{ result = $full })
    New-NvProbeRunCase 'live limit then a limited exec: not reached' 'codex' @((New-NvProbeRunScript -Fixture 'codex-limit' -ExitCode 1)) -Rpc ([ordered]@{ result = $full })

    # --- run: values the parsers cannot take ---
    $init = '{"type":"system","subtype":"init","session_id":"s","model":"claude-fake-1","permissionMode":"auto"}'
    $errLine = { param($status) '{"is_error":true,"num_turns":1,"subtype":"success","result":"API Error: boom","session_id":"s","permission_denials":[],"api_error_status":' + $status + ',"type":"result"}' }
    $ev = { param($rs) '{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":' + $rs + ',"rateLimitType":"five_hour"},"session_id":"s"}' }
    $limRes = { param($text) '{"is_error":true,"num_turns":1,"subtype":"success","result":"' + $text + '","session_id":"s","permission_denials":[],"type":"result"}' }
    foreach ($row in @(
            @('an api_error_status "x"', @($init, (& $errLine '"x"'))),
            @('an api_error_status 99999999999', @($init, (& $errLine '99999999999'))),
            @('an api_error_status 529', @($init, (& $errLine '529'))),
            @('an api_error_status 401', @($init, (& $errLine '401'))),
            @('an api_error_status 429', @($init, (& $errLine '429'))),
            @('an api_error_status null', @($init, (& $errLine 'null'))),
            @('a rejected event with resetsAt "soon"', @($init, (& $ev '"soon"'), (& $limRes 'You have hit your session limit'))),
            @('a rejected event with resetsAt 1e13', @($init, (& $ev '1e13'), (& $limRes 'You have hit your session limit'))),
            @('a rejected event with resetsAt 1790000000', @($init, (& $ev '1790000000'), (& $limRes 'You have hit your session limit'))),
            @('a rejected event with resetsAt 0', @($init, (& $ev '0'), (& $limRes 'You have hit your session limit'))),
            @('a limit reached| with 10 digits', @($init, (& $limRes 'Claude AI usage limit reached|1790000000'))),
            @('a limit reached| with 13 digits', @($init, (& $limRes 'Claude AI usage limit reached|1790000000000'))),
            @('a limit reached| with 20 digits', @($init, (& $limRes 'Claude AI usage limit reached|17900000001790000000'))),
            @('a limit reached| with no digits', @($init, (& $limRes 'Claude AI usage limit reached|soon')))
        )) {
        New-NvProbeRunCase $row[0] 'claude' @((New-NvProbeRunScript -Lines $row[1] -ExitCode 1))
    }

    # --- run: the real captures (tests/fixtures/probe, S69) ---
    foreach ($name in 'claude-allowed', 'claude-logged-out', 'claude-timeout', 'codex-logged-out') {
        $cap = Get-NvProbeCapture $name
        $one = New-NvProbeRunScript -Lines $cap.Lines -ExitCode $cap.ExitCode -StdErr $cap.StdErr -Stopped $cap.Stopped
        $runs = @($one, $one)
        $model = $(if ($cap.Provider -ceq 'codex') { 'gpt-5' } else { 'opus' })
        New-NvProbeRunCase "real: $name" $cap.Provider $runs
        New-NvProbeRunCase "real: $name, a chat model" $cap.Provider $runs ([ordered]@{ model = $model })
        New-NvProbeRunCase "real: $name, a runModel" $cap.Provider $runs ([ordered]@{ model = $model; runModel = 'haiku' })
    }

    # --- livelimit ---
    $w5 = { param($p = 100, $r = 3600, $m = 300) New-NvProbeWindow $p $m (& $T $r) }
    $wk = { param($p = 100, $r = 86400, $m = 10080) New-NvProbeWindow $p $m (& $T $r) }
    New-NvProbeLiveCase '5h window full' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5))) })
    New-NvProbeLiveCase 'week window full' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 40) (& $wk))) })
    New-NvProbeLiveCase 'both full: the later reset wins' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5) (& $wk))) })
    New-NvProbeLiveCase 'both full: the later reset wins, secondary first' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $wk) (& $w5))) })
    New-NvProbeLiveCase 'both full, the same reset' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 100 3600 300) (& $w5 100 3600 10080))) })
    New-NvProbeLiveCase 'a full window whose reset is past' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 100 -60))) })
    New-NvProbeLiveCase 'a full window whose reset is now' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 100 0))) })
    New-NvProbeLiveCase 'a full window one second ahead' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 100 1))) })
    New-NvProbeLiveCase 'a window at 99.9' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 99.9))) })
    New-NvProbeLiveCase 'a window over 100' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 150))) })
    New-NvProbeLiveCase 'a full window, one past and one ahead' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 100 -60) (& $wk 100 7200))) })
    New-NvProbeLiveCase 'nothing full, nothing said' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 40) (& $wk 10))) })
    New-NvProbeLiveCase 'rateLimitReachedType alone' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 40) $null 'plus' 'rate_limit_reached')) })
    New-NvProbeLiveCase 'rateLimitReachedType with a full window' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5) $null 'plus' 'rate_limit_reached')) })
    New-NvProbeLiveCase 'ordinaryUsageAllowed false alone' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 40)) $false) })
    New-NvProbeLiveCase 'ordinaryUsageAllowed true' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 40)) $true) })
    New-NvProbeLiveCase 'ordinaryUsageAllowed false with both said' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 40) $null 'plus' 'rate_limit_reached') $false) })
    New-NvProbeLiveCase 'ordinaryUsageAllowed a string' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5 40)) 'false') })
    New-NvProbeLiveCase 'credits that could carry a turn' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5) $null 'plus' $null ([ordered]@{ hasCredits = $true; unlimited = $false; balance = '5' }))) })
    New-NvProbeLiveCase 'unlimited credits' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5) $null 'plus' $null ([ordered]@{ hasCredits = $false; unlimited = $true }))) })
    New-NvProbeLiveCase 'credits that are none' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5) $null 'plus' $null ([ordered]@{ hasCredits = $false; unlimited = $false; balance = $null }))) })
    New-NvProbeLiveCase 'credits as the string true' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5) $null 'plus' $null ([ordered]@{ hasCredits = 'true' }))) })
    New-NvProbeLiveCase 'the rateLimitsByLimitId.codex fallback' ([ordered]@{ result = (New-NvProbeReply $null $null (New-NvProbeSnap (& $w5))) })
    New-NvProbeLiveCase 'the fallback when rateLimits has no window' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap) $null (New-NvProbeSnap (& $w5 100 7200))) })
    New-NvProbeLiveCase 'the fallback has no window either' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap) $null (New-NvProbeSnap)) })
    New-NvProbeLiveCase 'snake case names' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 100 300 (& $T 3600) -Snake))) })
    New-NvProbeLiveCase 'camel and snake names in one answer' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 100 300 (& $T 3600) -Snake) (& $wk))) })
    foreach ($m in 0, 1, 300, 301, 10080, 10081, 43200) {
        New-NvProbeLiveCase "primary window of $m minutes" ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 100 $m (& $T 3600)))) })
        New-NvProbeLiveCase "secondary window of $m minutes" ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap $null (New-NvProbeWindow 100 $m (& $T 3600)))) })
    }
    New-NvProbeLiveCase 'a window with no length: primary 5h, secondary week' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 100 $null (& $T 3600)) (New-NvProbeWindow 100 $null (& $T 7200)))) })
    New-NvProbeLiveCase 'a window with no used percent is left out' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap ([ordered]@{ windowDurationMins = 300; resetsAt = (& $T 3600) }) (& $wk))) })
    New-NvProbeLiveCase 'a reset that does not convert: none, no throw' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 100 300 99999999999999))) })
    New-NvProbeLiveCase 'a reset that does not convert, with a reached type' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 100 300 99999999999999) $null 'plus' 'rate_limit_reached')) })
    New-NvProbeLiveCase 'a reset of zero' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 100 300 0))) })
    New-NvProbeLiveCase 'no reset at all' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap ([ordered]@{ usedPercent = 100; windowDurationMins = 300 }))) })
    New-NvProbeLiveCase 'usedPercent "x"' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 'x' 300 (& $T 3600)))) })
    New-NvProbeLiveCase 'usedPercent "100" as text' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow '100' 300 (& $T 3600)))) })
    New-NvProbeLiveCase 'windowDurationMins "x"' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 100 'x' (& $T 3600)))) })
    New-NvProbeLiveCase 'windowDurationMins 300.5' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 100 300.5 (& $T 3600)))) })
    New-NvProbeLiveCase 'windowDurationMins 301.5' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (New-NvProbeWindow 100 301.5 (& $T 3600)))) })
    New-NvProbeLiveCase 'a plan type and a type of the reply' ([ordered]@{ result = (New-NvProbeReply (New-NvProbeSnap (& $w5) $null 'pro')) })
    New-NvProbeLiveCase 'an empty reply' ([ordered]@{ result = [ordered]@{} })
    New-NvProbeLiveCase 'a reply of null' ([ordered]@{ result = $null })
    New-NvProbeLiveCase 'no answer' $null
    New-NvProbeLiveCase 'the rpc throws' ([ordered]@{ throw = 'the pipe broke' })

    # --- limittext ---
    $longMsg = 'You''ve hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro), visit https://chatgpt.com/codex/settings/usage to purchase more credits or try again at Sep 21st, 2026 8:37 AM.'
    New-NvProbeTextCase 'the codex message' $longMsg $true
    New-NvProbeTextCase 'the codex message, twice' ($longMsg + ' ' + $longMsg) $true
    New-NvProbeTextCase 'the same day' 'try again at 8:37 PM.' $true $true
    New-NvProbeTextCase 'the same day, 12:05 AM' 'try again at 12:05 AM.' $true $true
    New-NvProbeTextCase 'the same day, 12:05 PM' 'try again at 12:05 PM.' $true $true
    New-NvProbeTextCase 'the same day, lower case' 'try again at 8:37 pm.' $true $true
    New-NvProbeTextCase 'the same day, no space before PM' 'try again at 8:37PM.' $false $true
    New-NvProbeTextCase 'the same day, 24-hour' 'try again at 14:30.' $false $true
    New-NvProbeTextCase 'the same day, no minutes' 'try again at 5 PM.' $false $true
    foreach ($row in @(
            @('ordinal st', 'try again at Sep 21st, 2026 8:37 AM.'), @('ordinal nd', 'try again at Sep 22nd, 2026 8:37 AM.'), @('ordinal rd', 'try again at Sep 23rd, 2026 8:37 AM.'),
            @('ordinal th', 'try again at Sep 24th, 2026 8:37 AM.'), @('no ordinal', 'try again at Sep 25, 2026 8:37 AM.'), @('a one-digit hour pm', 'try again at Oct 3, 2026 9:05 PM.'),
            @('midnight', 'try again at Oct 3, 2026 12:00 AM.'), @('noon', 'try again at Oct 3, 2026 12:00 PM.'), @('the year end', 'try again at Dec 31, 2026 11:59 PM.'),
            @('a leap day', 'try again at Feb 29, 2028 1:00 AM.'), @('a day that is not', 'try again at Feb 29, 2026 1:00 AM.'), @('the last instant of year 9999', 'try again at Dec 31, 9999 11:59 PM.'),
            @('the Try Again case', 'Try Again At Sep 21, 2026 8:37 AM.'), @('Sept spelled out', 'try again at September 21, 2026 8:37 AM.'), @('Sept with 4 letters', 'try again at Sept 21, 2026 8:37 AM.'),
            @('a text after the period', 'try again at Sep 21, 2026 8:37 AM. Thanks.'), @('a new line ends it', "try again at Sep 21, 2026 8:37 AM`nmore"),
            @('a zone in brackets', 'try again at Sep 21, 2026 8:37 AM (Asia/Seoul).'), @('an ISO time', 'try again at 2026-09-21 08:37.'), @('an ISO instant with Z', 'try again at 2026-09-21T08:37:00Z.'),
            @('an ISO instant with an offset', 'try again at 2026-09-21T08:37:00+09:00.'), @('a date with no time', 'try again at Sep 21, 2026.'), @('a numeric date', 'try again at 9/21/2026 8:37 AM.'),
            @('a day-first date', 'try again at 21 Sep 2026 8:37 AM.'), @('a weekday', 'try again at Mon, Sep 21, 2026 8:37 AM.')
        )) {
        New-NvProbeTextCase $row[0] $row[1] ($row[0] -in 'ordinal st', 'ordinal nd', 'ordinal rd', 'ordinal th', 'no ordinal', 'a one-digit hour pm', 'midnight', 'noon', 'the year end', 'a leap day')
    }
    New-NvProbeTextCase 'the codex message with a month in the text' 'You hit your usage limit on Sep 1. try again at Oct 5th, 2026 3:15 PM.'
    foreach ($row in @(
            @('5 minutes', 'try again in 5 minutes.'), @('1 minute', 'try again in 1 minute.'), @('5 min', 'try again in 5 min.'), @('5 mins', 'try again in 5 mins.'), @('0 minutes', 'try again in 0 minutes.'),
            @('2 hours', 'try again in 2 hours.'), @('1 hour', 'try again in 1 hour.'), @('3 hrs', 'try again in 3 hrs.'), @('1 hr', 'try again in 1 hr.'), @('4 days', 'try again in 4 days.'),
            @('1 day', 'try again in 1 day.'), @('a long run of days', 'try again in 3650 days.'), @('upper case', 'TRY AGAIN IN 5 MINUTES.'), @('no space before the unit', 'try again in 5minutes.'),
            @('several spaces', 'try again in 5   minutes.'), @('a leading zero', 'try again in 05 minutes.'), @('a minute and more', 'try again in 5 minutes 30 seconds.'),
            @('a unit after text', 'try again in about 5 minutes.'), @('in a moment', 'try again in a moment.'), @('in a few minutes', 'try again in a few minutes.'),
            @('seconds', 'try again in 30 seconds.'), @('weeks', 'try again in 2 weeks.'), @('a fraction', 'try again in 1.5 hours.'), @('hours and minutes', 'try again in 1 hour 30 minutes.'),
            @('a negative', 'try again in -5 minutes.'), @('the int limit', 'try again in 2147483647 minutes.'), @('past the int limit', 'try again in 2147483648 minutes.'),
            @('past year 9999 in minutes', 'try again in 99999999 minutes.'), @('past year 9999 in hours', 'try again in 99999999 hours.'), @('past year 9999 in days', 'try again in 9999999 days.'),
            @('99999999999 minutes', 'try again in 99999999999 minutes.'), @('the days that fit', 'try again in 2900000 days.')
        )) {
        New-NvProbeTextCase $row[0] $row[1] ($row[0] -in '5 minutes', '1 minute', '5 min', '5 mins', '0 minutes', '2 hours', '1 hour', '3 hrs', '1 hr', '4 days', '1 day', 'upper case', 'a leading zero')
    }
    New-NvProbeTextCase 'no clause' 'You have hit your usage limit.'
    New-NvProbeTextCase 'an empty text' ''
    New-NvProbeTextCase 'the clause with nothing after it' 'try again at'
    New-NvProbeTextCase 'the clause with a period at once' 'try again at .'
    New-NvProbeTextCase 'the words in another order' 'at Sep 21, 2026 8:37 AM try again.'
    New-NvProbeTextCase 'tomorrow' 'try again tomorrow at 8:37 AM.'
    New-NvProbeTextCase 'later' 'try again later.'

    # --- find: Get-ChatqExePick over a tree ---
    New-NvProbeFindCase 'an override to a missing file' -Override ([ordered]@{ CHATQ_CLAUDE = '{root}/missing/claude.exe' })
    New-NvProbeFindCase 'an override to a missing file, codex' 'codex' -Override ([ordered]@{ CHATQ_CODEX = '{root}/missing/codex.exe' })
    New-NvProbeFindCase 'the codex override is not the claude one' -Files 'bin1/claude.exe' -Path 'bin1' -Override ([ordered]@{ CHATQ_CODEX = '{root}/x/codex.exe' })
    New-NvProbeFindCase 'an override beats PATH' -Files 'bin1/claude.exe' -Path 'bin1' -Override ([ordered]@{ CHATQ_CLAUDE = 'C:/over/claude.cmd' })
    New-NvProbeFindCase 'an empty override is none' -Files 'bin1/claude.exe' -Path 'bin1' -Override ([ordered]@{ CHATQ_CLAUDE = '' })
    New-NvProbeFindCase '.cmd and .exe in one folder' -Files 'bin1/claude.cmd', 'bin1/claude.exe' -Path 'bin1'
    New-NvProbeFindCase '.cmd and .exe in one folder, PATHEXT with .CMD first' -Files 'bin1/claude.cmd', 'bin1/claude.exe' -Path 'bin1' -Pathext '.CMD;.EXE'
    New-NvProbeFindCase 'a .cmd alone' -Files 'bin1/claude.cmd' -Path 'bin1'
    New-NvProbeFindCase 'a .cmd and nothing in PATHEXT for it' -Files 'bin1/claude.cmd' -Path 'bin1' -Pathext '.EXE'
    New-NvProbeFindCase 'two PATH folders, .cmd first' -Files 'bin1/claude.cmd', 'bin2/claude.exe' -Path 'bin1', 'bin2'
    New-NvProbeFindCase 'two PATH folders, .exe first' -Files 'bin1/claude.exe', 'bin2/claude.cmd' -Path 'bin1', 'bin2'
    New-NvProbeFindCase 'claude on PATH under ~/.local/bin: local' -Files 'u/.local/bin/claude.exe' -Path 'u/.local/bin'
    New-NvProbeFindCase 'claude under ~/.local/bin, off PATH: local' -Files 'u/.local/bin/claude.exe'
    New-NvProbeFindCase 'PATH beats ~/.local/bin' -Files 'bin1/claude.exe', 'u/.local/bin/claude.exe' -Path 'bin1'
    New-NvProbeFindCase 'claude under ~/.claude/local with no CLAUDE_CONFIG_DIR' -Files 'u/.claude/local/claude.exe'
    New-NvProbeFindCase 'claude under CLAUDE_CONFIG_DIR/local' -Files 'cfg/local/claude.exe' -ConfigDir 'cfg'
    New-NvProbeFindCase 'claude under ~/.claude/local with CLAUDE_CONFIG_DIR elsewhere' -Files 'u/.claude/local/claude.exe' -ConfigDir 'cfg'
    New-NvProbeFindCase 'claude on PATH under CLAUDE_CONFIG_DIR/local: local' -Files 'cfg/local/claude.exe' -Path 'cfg/local' -ConfigDir 'cfg'
    New-NvProbeFindCase 'claude on PATH in a folder of its own: PATH' -Files 'bin1/claude.exe' -Path 'bin1'
    New-NvProbeFindCase 'codex under ~/.local/bin, off PATH: not found' 'codex' -Files 'u/.local/bin/codex.exe'
    New-NvProbeFindCase 'codex under ~/.local/bin, on PATH: PATH' 'codex' -Files 'u/.local/bin/codex.exe' -Path 'u/.local/bin'
    New-NvProbeFindCase 'codex under ~/.claude/local: not found' 'codex' -Files 'u/.claude/local/codex.exe'
    New-NvProbeFindCase 'copilot on PATH' 'copilotcli' -Files 'bin1/copilot.exe' -Path 'bin1'
    New-NvProbeFindCase 'copilot: a copilot-shim first on PATH is passed over' 'copilotcli' -Files 'ext/copilot-shim/copilot.cmd', 'bin1/copilot.exe' -Path 'ext/copilot-shim', 'bin1'
    New-NvProbeFindCase 'copilot: a copilot-shim alone is none' 'copilotcli' -Files 'ext/copilot-shim/copilot.cmd' -Path 'ext/copilot-shim'
    New-NvProbeFindCase 'copilot: the override' 'copilotcli' -Path 'bin1' -Override ([ordered]@{ CHATQ_COPILOTCLI = 'C:/over/copilot.cmd' })
    New-NvProbeFindCase 'bundled: one extension' -Files 'u/.vscode/extensions/anthropic.claude-code-2.0.5-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: two versions in one root' -Files 'u/.vscode/extensions/anthropic.claude-code-2.0.5-win32-x64/resources/native-binary/claude.exe', 'u/.vscode/extensions/anthropic.claude-code-2.1.0-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: 2.10 beats 2.9' -Files 'u/.vscode/extensions/anthropic.claude-code-2.9.0-win32-x64/resources/native-binary/claude.exe', 'u/.vscode/extensions/anthropic.claude-code-2.10.0-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: two roots, the newer in the later root' -Files 'u/.vscode/extensions/anthropic.claude-code-2.0.5-win32-x64/resources/native-binary/claude.exe', 'u/.cursor/extensions/anthropic.claude-code-2.1.0-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: two roots, the newer in the earlier root' -Files 'u/.vscode/extensions/anthropic.claude-code-2.1.0-win32-x64/resources/native-binary/claude.exe', 'u/.windsurf/extensions/anthropic.claude-code-2.0.5-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: a tie keeps the first root' -Files 'u/.vscode/extensions/anthropic.claude-code-2.1.0-win32-x64/resources/native-binary/claude.exe', 'u/.vscode-insiders/extensions/anthropic.claude-code-2.1.0-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: a name that does not parse' -Files 'u/.vscode/extensions/anthropic.claude-code-abc/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: a name that does not parse beside one that does' -Files 'u/.vscode/extensions/anthropic.claude-code-abc/resources/native-binary/claude.exe', 'u/.vscode/extensions/anthropic.claude-code-1.0.0/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: a four-part version' -Files 'u/.vscode/extensions/anthropic.claude-code-2.1.0.5-win32-x64/resources/native-binary/claude.exe', 'u/.vscode/extensions/anthropic.claude-code-2.1.0-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: a five-part version does not parse' -Files 'u/.vscode/extensions/anthropic.claude-code-2.1.0.5.6-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: a two-part version' -Files 'u/.vscode/extensions/anthropic.claude-code-2.1-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: a one-part version does not parse' -Files 'u/.vscode/extensions/anthropic.claude-code-2-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: no suffix after the version' -Files 'u/.vscode/extensions/anthropic.claude-code-2.1.0/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: the newest has no binary' -Files 'u/.vscode/extensions/anthropic.claude-code-2.0.5-win32-x64/resources/native-binary/claude.exe' -Dirs 'u/.vscode/extensions/anthropic.claude-code-2.9.0-win32-x64/resources/native-binary'
    New-NvProbeFindCase 'bundled: a version with a leading zero' -Files 'u/.vscode/extensions/anthropic.claude-code-02.01.0-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: a version in a different case of the extension name' -Files 'u/.vscode/extensions/Anthropic.Claude-Code-2.1.0-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'bundled: the binary in the wrong folder' -Files 'u/.vscode/extensions/anthropic.claude-code-2.1.0-win32-x64/claude.exe'
    New-NvProbeFindCase 'bundled: another editor, not a listed root' -Files 'u/.vscodium/extensions/anthropic.claude-code-2.1.0-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'local beats bundled' -Files 'u/.local/bin/claude.exe', 'u/.vscode/extensions/anthropic.claude-code-2.1.0-win32-x64/resources/native-binary/claude.exe'
    New-NvProbeFindCase 'codex: nested under bin' 'codex' -Files 'u/.vscode/extensions/openai.chatgpt-26.1.0-win32-x64/bin/windows-x86_64/codex.exe'
    New-NvProbeFindCase 'codex: nested deeper' 'codex' -Files 'u/.vscode/extensions/openai.chatgpt-26.1.0-win32-x64/bin/a/b/codex.exe'
    New-NvProbeFindCase 'codex: two binaries under bin' 'codex' -Files 'u/.vscode/extensions/openai.chatgpt-26.1.0-win32-x64/bin/a/codex.exe', 'u/.vscode/extensions/openai.chatgpt-26.1.0-win32-x64/bin/b/codex.exe'
    New-NvProbeFindCase 'codex: two versions' 'codex' -Files 'u/.vscode/extensions/openai.chatgpt-26.1.0-win32-x64/bin/a/codex.exe', 'u/.vscode/extensions/openai.chatgpt-26.2.0-win32-x64/bin/a/codex.exe'
    New-NvProbeFindCase 'codex: no bin folder' 'codex' -Files 'u/.vscode/extensions/openai.chatgpt-26.1.0-win32-x64/codex.exe'
    New-NvProbeFindCase 'codex: PATH beats bundled' 'codex' -Files 'bin1/codex.cmd', 'u/.vscode/extensions/openai.chatgpt-26.1.0-win32-x64/bin/a/codex.exe' -Path 'bin1'
    New-NvProbeFindCase 'nothing at all'
    New-NvProbeFindCase 'nothing at all, codex' 'codex'
    New-NvProbeFindCase 'a PATH folder that does not exist' -Path 'nope'
    New-NvProbeFindCase 'HOMEDRIVE and HOMEPATH hold a local claude: not found' -Files 'home2/.local/bin/claude.exe' -HomeTree 'home2'
    New-NvProbeFindCase 'HOMEDRIVE and HOMEPATH hold a bundled claude: not found' -Files 'home2/.vscode/extensions/anthropic.claude-code-2.1.0-win32-x64/resources/native-binary/claude.exe' -HomeTree 'home2'
    New-NvProbeFindCase 'USERPROFILE holds a local claude, HOMEPATH another' -Files 'u/.local/bin/claude.exe', 'home2/.local/bin/claude.exe' -HomeTree 'home2'

    # --- blocks: Get-ChatqClaudeBlock ---
    $proj = 'projects/p1'
    New-NvProbeBlockCase 'claude: a future rejected reset' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 3600)))
    New-NvProbeBlockCase 'claude: a past rejected reset' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord -60)))
    New-NvProbeBlockCase 'claude: a reset now' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 0)))
    New-NvProbeBlockCase 'claude: no type is wide' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 3600 -Type $null)))
    foreach ($ty in 'seven_day', 'session', 'weekly_all', 'weekly', 'seven_day_opus', 'weekly_scoped', 'five_hour_sonnet', 'FIVE_HOUR') {
        New-NvProbeBlockCase "claude: type $ty" 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 3600 -Type $ty)))
    }
    New-NvProbeBlockCase 'claude: a status that is not rejected' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 3600 -Status 'allowed_warning')))
    New-NvProbeBlockCase 'claude: no timestamp on the record' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 3600 -NoTimestamp)))
    New-NvProbeBlockCase 'claude: a spaced key is not found' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" ((New-NvProbeClaudeRecord 3600).Replace('"quotaLimits":{', '"quotaLimits": {'))))
    New-NvProbeBlockCase 'claude: two records in a file, the later reset wins' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" ((New-NvProbeClaudeRecord 3600 -At -900) + "`n" + (New-NvProbeClaudeRecord 7200 'seven_day' -At -600))))
    New-NvProbeBlockCase 'claude: two records in a file, the earlier reset is the later line' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" ((New-NvProbeClaudeRecord 7200 'seven_day' -At -900) + "`n" + (New-NvProbeClaudeRecord 3600 -At -600))))
    New-NvProbeBlockCase 'claude: two files' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 3600) 120), (New-NvProbeFile 'projects/p2/s2.jsonl' (New-NvProbeClaudeRecord 9000 'seven_day') 300))
    New-NvProbeBlockCase 'claude: the same reset in two files keeps the first read' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 3600 -At -300) 120), (New-NvProbeFile 'projects/p2/s2.jsonl' (New-NvProbeClaudeRecord 3600 -At -900) 300))
    New-NvProbeBlockCase 'claude: a file older than 8 days' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 3600) (8 * 86400 + 60)))
    New-NvProbeBlockCase 'claude: a file just inside 8 days' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 3600) (8 * 86400 - 60)))
    New-NvProbeBlockCase 'claude: a subagent transcript inside 6 hours' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" '{"type":"user"}' 60), (New-NvProbeFile "$proj/s1/subagents/a1.jsonl" (New-NvProbeClaudeRecord 3600) 3600))
    New-NvProbeBlockCase 'claude: a subagent transcript past 6 hours' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" '{"type":"user"}' 60), (New-NvProbeFile "$proj/s1/subagents/a1.jsonl" (New-NvProbeClaudeRecord 3600) (6 * 3600 + 60)))
    New-NvProbeBlockCase 'claude: a file of plain text' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" 'nothing to see'))
    New-NvProbeBlockCase 'claude: an empty home' 'claude' @()
    New-NvProbeBlockCase 'claude: a record cut in half' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" '{"quotaLimits":{"status":"rejected","resetsAt":17'))
    # the usage cache
    $cacheFull = New-NvProbeUsageCache -Limits @((New-NvProbeUsageLimit 'session' 100 3600))
    New-NvProbeBlockCase 'claude: only a usage cache, full' 'claude' @((New-NvProbeFile '.claude.json' $cacheFull))
    New-NvProbeBlockCase 'claude: a usage cache, not full' 'claude' @((New-NvProbeFile '.claude.json' (New-NvProbeUsageCache -Limits @((New-NvProbeUsageLimit 'session' 99 3600)))))
    New-NvProbeBlockCase 'claude: a usage cache whose reset is past' 'claude' @((New-NvProbeFile '.claude.json' (New-NvProbeUsageCache -Limits @((New-NvProbeUsageLimit 'session' 100 -60)))))
    New-NvProbeBlockCase 'claude: a usage cache fetched before the window' 'claude' @((New-NvProbeFile '.claude.json' (New-NvProbeUsageCache -FetchedAgo (9 * 86400) -Limits @((New-NvProbeUsageLimit 'weekly_all' 100 3600)))))
    New-NvProbeBlockCase 'claude: a usage cache with a scope' 'claude' @((New-NvProbeFile '.claude.json' (New-NvProbeUsageCache -Limits @((New-NvProbeUsageLimit 'weekly_scoped' 100 3600 'Fable')))))
    New-NvProbeBlockCase 'claude: a usage cache of a model-only kind' 'claude' @((New-NvProbeFile '.claude.json' (New-NvProbeUsageCache -Limits @((New-NvProbeUsageLimit 'seven_day_opus' 100 3600)))))
    New-NvProbeBlockCase 'claude: a usage cache with two full limits' 'claude' @((New-NvProbeFile '.claude.json' (New-NvProbeUsageCache -Limits @((New-NvProbeUsageLimit 'session' 100 3600), (New-NvProbeUsageLimit 'weekly_all' 100 86400)))))
    New-NvProbeBlockCase 'claude: a usage cache with no fetchedAtMs' 'claude' @((New-NvProbeFile '.claude.json' ('{"cachedUsageUtilization":{"utilization":{"limits":[' + (New-NvProbeUsageLimit 'session' 100 3600) + ']}}}')))
    New-NvProbeBlockCase 'claude: a usage cache later than the transcript' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 3600)), (New-NvProbeFile '.claude.json' (New-NvProbeUsageCache -Limits @((New-NvProbeUsageLimit 'weekly_all' 100 86400)))))
    New-NvProbeBlockCase 'claude: a usage cache earlier than the transcript' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 86400 'seven_day')), (New-NvProbeFile '.claude.json' $cacheFull))
    New-NvProbeBlockCase 'claude: a usage cache the same as the transcript' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 3600 'session')), (New-NvProbeFile '.claude.json' $cacheFull))
    New-NvProbeBlockCase 'claude: a usage cache with a kind of nothing' 'claude' @((New-NvProbeFile '.claude.json' ('{"cachedUsageUtilization":{"fetchedAtMs":' + ((Get-NvProbeEpoch -1200) * 1000) + ',"utilization":{"limits":[{"percent":100,"resets_at":"' + (Get-NvProbeStampAt 3600) + '"}]}}}')))
    New-NvProbeBlockCase 'claude: a usage cache with a limit that is null' 'claude' @((New-NvProbeFile '.claude.json' ('{"cachedUsageUtilization":{"fetchedAtMs":' + ((Get-NvProbeEpoch -1200) * 1000) + ',"utilization":{"limits":[null,' + (New-NvProbeUsageLimit 'session' 100 3600) + ']}}}')))
    New-NvProbeBlockCase 'claude: a usage cache that does not parse' 'claude' @((New-NvProbeFile '.claude.json' '{"cachedUsageUtilization":{"fetchedAtMs":12,'))
    # throws
    New-NvProbeBlockCase 'claude: resetsAt "x" throws' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 0 -RawResets '"x"')))
    New-NvProbeBlockCase 'claude: resetsAt past the int64 range throws' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 0 -RawResets '99999999999999999999')))
    New-NvProbeBlockCase 'claude: resetsAt too big for a date throws' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 0 -RawResets '99999999999999')))
    New-NvProbeBlockCase 'claude: resetsAt 0 is no reset' 'claude' @((New-NvProbeFile "$proj/s1.jsonl" (New-NvProbeClaudeRecord 0 -RawResets '0')))
    New-NvProbeBlockCase 'claude: fetchedAtMs "x" throws' 'claude' @((New-NvProbeFile '.claude.json' (New-NvProbeUsageCache -RawFetched '"x"' -Limits @((New-NvProbeUsageLimit 'session' 100 3600)))))
    New-NvProbeBlockCase 'claude: a usage percent "x" throws' 'claude' @((New-NvProbeFile '.claude.json' (New-NvProbeUsageCache -Limits @((New-NvProbeUsageLimit 'session' '"x"' 3600)))))
    New-NvProbeBlockCase 'claude: a usage percent "100" as text' 'claude' @((New-NvProbeFile '.claude.json' (New-NvProbeUsageCache -Limits @((New-NvProbeUsageLimit 'session' '"100"' 3600)))))

    # --- blocks: Get-ChatqCodexBlock ---
    $roll = 'sessions/2026/10/15/rollout-a.jsonl'
    $full5 = New-NvProbeCodexRecord @(100.0, 300, (& $T 3600)) @(12.0, 10080, (& $T 259200))
    New-NvProbeBlockCase 'codex: a full 5h window' 'codex' @((New-NvProbeFile $roll $full5))
    New-NvProbeBlockCase 'codex: a full week window' 'codex' @((New-NvProbeFile $roll (New-NvProbeCodexRecord @(10.0, 300, (& $T 3600)) @(100.0, 10080, (& $T 259200)))))
    New-NvProbeBlockCase 'codex: both full: the later reset wins' 'codex' @((New-NvProbeFile $roll (New-NvProbeCodexRecord @(100.0, 300, (& $T 3600)) @(100.0, 10080, (& $T 259200)))))
    New-NvProbeBlockCase 'codex: neither full' 'codex' @((New-NvProbeFile $roll (New-NvProbeCodexRecord @(10.0, 300, (& $T 3600)) @(12.0, 10080, (& $T 259200)))))
    New-NvProbeBlockCase 'codex: full, the reset past' 'codex' @((New-NvProbeFile $roll (New-NvProbeCodexRecord @(100.0, 300, (& $T -60)) $null)))
    New-NvProbeBlockCase 'codex: full at 99.99' 'codex' @((New-NvProbeFile $roll (New-NvProbeCodexRecord @(99.99, 300, (& $T 3600)) $null)))
    New-NvProbeBlockCase 'codex: a window of 301 minutes is a week' 'codex' @((New-NvProbeFile $roll (New-NvProbeCodexRecord @(100.0, 301, (& $T 3600)) $null)))
    New-NvProbeBlockCase 'codex: a window of 43200 minutes is a month' 'codex' @((New-NvProbeFile $roll (New-NvProbeCodexRecord @(100.0, 43200, (& $T 3600)) $null)))
    New-NvProbeBlockCase 'codex: the newest snapshot has no window: the answer, none' 'codex' @((New-NvProbeFile $roll ($full5 + "`n" + (New-NvProbeCodexRecord -NoLimits -At -300))))
    New-NvProbeBlockCase 'codex: a newer snapshot clears an older full one' 'codex' @((New-NvProbeFile $roll ($full5 + "`n" + (New-NvProbeCodexRecord @(5.0, 300, (& $T 18000)) $null -At -300))))
    New-NvProbeBlockCase 'codex: an older full snapshot, a newer one with no window' 'codex' @((New-NvProbeFile $roll ((New-NvProbeCodexRecord -NoLimits -At -900) + "`n" + $full5)))
    New-NvProbeBlockCase 'codex: the last line is half there' 'codex' @((New-NvProbeFile $roll ($full5 + "`n" + '{"timestamp":"2026-10-15T08:59:00.000Z","payload":{"rate_limits":{"limit_id":"codex","primary":{"used_percent":100.0,"window_min')))
    New-NvProbeBlockCase 'codex: two rollouts, the newer is looked at first' 'codex' @((New-NvProbeFile $roll $full5 600), (New-NvProbeFile 'sessions/2026/10/15/rollout-b.jsonl' (New-NvProbeCodexRecord @(5.0, 300, (& $T 18000)) $null) 60))
    New-NvProbeBlockCase 'codex: the newer rollout has no snapshot, the older has' 'codex' @((New-NvProbeFile $roll $full5 600), (New-NvProbeFile 'sessions/2026/10/15/rollout-b.jsonl' '{"type":"event_msg"}' 60))
    New-NvProbeBlockCase 'codex: a spaced key' 'codex' @((New-NvProbeFile $roll ($full5.Replace('"rate_limits":{', '"rate_limits": {'))))
    New-NvProbeBlockCase 'codex: no sessions' 'codex' @()
    New-NvProbeBlockCase 'codex: a rollout with no snapshot' 'codex' @((New-NvProbeFile $roll '{"type":"event_msg"}'))
    New-NvProbeBlockCase 'codex: used_percent "x" throws' 'codex' @((New-NvProbeFile $roll ('{"timestamp":"' + (Get-NvProbeStampAt -600) + '","payload":{"rate_limits":{"limit_id":"codex","primary":{"used_percent":"x","window_minutes":300,"resets_at":' + (& $T 3600) + '},"secondary":null}}}')))
    New-NvProbeBlockCase 'codex: resets_at "x" throws' 'codex' @((New-NvProbeFile $roll ('{"timestamp":"' + (Get-NvProbeStampAt -600) + '","payload":{"rate_limits":{"limit_id":"codex","primary":{"used_percent":100,"window_minutes":300,"resets_at":"x"},"secondary":null}}}')))
    New-NvProbeBlockCase 'codex: a reset too big for a date: no window time' 'codex' @((New-NvProbeFile $roll (New-NvProbeCodexRecord @(100.0, 300, 99999999999999) $null)))
} -Expect {
    param($In, $Name)
    switch ([string]$In.set) {
        'run' { return , @(Get-NvProbeRun $In $Name) }
        'livelimit' { return (Get-NvProbeLive $In $Name) }
        'limittext' { return , @(Get-NvProbeText $In) }
        'find' { return (Get-NvProbeFind $In $Name) }
        'blocks' { return (Get-NvProbeBlock $In $Name) }
        default { throw "no probe set '$($In.set)'" }
    }
}
