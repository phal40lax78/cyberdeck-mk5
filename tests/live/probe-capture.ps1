<#
Captures what a real claude or codex probe prints, as a fixture for the native
probe's vectors (Tier 1 S69):

  powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\probe-capture.ps1 -Case <name> -Real [options]
  powershell -File tests\live\probe-capture.ps1 -List

It runs PowerShell's own probe (Invoke-ChatqProbe, so the probe's own command
line, home, model and timeout) with Invoke-ChatqProcess standing between it
and the CLI to keep what came back, scrubs that (tests/live/probe-scrub.ps1),
and writes tests/fixtures/probe/<case>.json:

  { "provider", "lines", "stderr", "exitCode" }   "lines" are stdout's, one
  each; "stopped" ("timeout") is there when chatq cut the CLI off, "made" when
  the file is no capture but a recorded reply raised to 100%.

-Case names the capture, and what the probe must have said of it: a limited
case that the probe called allowed is a wrong capture and is not written
(-Force writes it). -ConfigDir is the CLAUDE_CONFIG_DIR / CODEX_HOME to probe
- a temp home with junk tokens for "logged out", never a real login's - and
-SetEnv NAME=value adds a variable for the CLI alone (HTTPS_PROXY for the
timeout). -Cwd, -Model and -RunModel are the job's.

The probe runs a real CLI, so it needs -Real: without it, this prints
HAND and stops. A stand-in under tests/ (CHATQ_CLAUDE / CHATQ_CODEX naming
tests\fake-claude.cmd) is no real CLI and runs without it. The tool is loaded
from a copy in data/live/probe-capture (as the tests/live/real-*.ps1 do), so
no real data/ is touched; nothing is written but the fixture and that copy.
Exit code: 0 written (or HAND), 1 refused or failed. Dot-sourced, it only
defines its functions (Invoke-ProbeCapture ...), for the test of it.
Pure ASCII; runs under Windows PowerShell 5.1 and pwsh 7.
#>
param(
    [string]$Case, [switch]$List, [switch]$Real,
    [string]$ConfigDir, [string]$Cwd, [string]$Model, [string]$RunModel,
    [string[]]$SetEnv, [string]$From, [string]$OutDir, [switch]$Force
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'probe-scrub.ps1')

$script:PcRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$script:PcTests = Join-Path $script:PcRoot 'tests'
$script:PcUtf8 = New-Object System.Text.UTF8Encoding $false

# kind: probe (a CLI run), appserver (account/rateLimits/read, no turn), made
$script:PcCases = [ordered]@{
    'claude-limited'         = @{ Provider = 'claude'; Kind = 'probe'; What = 'a lane at its limit' }
    'claude-allowed'         = @{ Provider = 'claude'; Kind = 'probe'; What = 'a lane that answers' }
    'claude-logged-out'      = @{ Provider = 'claude'; Kind = 'probe'; What = 'a temp -ConfigDir with junk tokens, or an empty one' }
    'claude-offline'         = @{ Provider = 'claude'; Kind = 'probe'; What = 'the network adapter off' }
    'claude-timeout'         = @{ Provider = 'claude'; Kind = 'probe'; What = '-SetEnv HTTPS_PROXY=http://10.255.255.1:9, cut near 180 s' }
    'codex-allowed'          = @{ Provider = 'codex'; Kind = 'probe'; What = 'a Codex that answers (the exec probe)' }
    'codex-logged-out'       = @{ Provider = 'codex'; Kind = 'probe'; What = 'a temp -ConfigDir with junk tokens, or an empty one' }
    'codex-offline'          = @{ Provider = 'codex'; Kind = 'probe'; What = 'the network adapter off' }
    'codex-appserver-full'   = @{ Provider = 'codex'; Kind = 'appserver'; What = 'account/rateLimits/read of an account with a full window' }
    'codex-appserver-made'   = @{ Provider = 'codex'; Kind = 'made'; What = 'the recorded reply (-From) raised to 100%, marked made' }
}

function Invoke-ProbeRun {
    # PowerShell's probe, with what the CLI printed kept. The two functions are
    # local to this one: the probe finds them before the tool's own, and they
    # are gone when it returns.
    param([string]$Provider, $Job)
    $pcOrig = Get-Command Invoke-ChatqProcess -CommandType Function
    $pcRec = [pscustomobject]@{ Calls = 0; Lines = (New-Object System.Collections.Generic.List[string]); Proc = $null }
    function Invoke-ChatqProcess {
        param([string]$Exe, [string[]]$ArgList, [string]$WorkDir, [string]$StdIn, [hashtable]$SetEnv, [string]$LogPath, [scriptblock]$OnLine, [scriptblock]$OnTick, [int]$TimeoutSec = 14400)
        $kept = $pcRec.Lines
        $inner = $OnLine
        $bound = @{}
        foreach ($k in $PSBoundParameters.Keys) { $bound[$k] = $PSBoundParameters[$k] }
        $bound['OnLine'] = { param($l) $kept.Add([string]$l); if ($inner) { & $inner $l } }.GetNewClosure()
        # a retry asks again: what is kept is the last run's
        $kept.Clear()
        $pcRec.Calls++
        $pcRec.Proc = & $pcOrig @bound
        return $pcRec.Proc
    }
    $answer = Invoke-ChatqProbe $Provider $Job
    return [pscustomobject]@{ Answer = $answer; Calls = $pcRec.Calls; Lines = @($pcRec.Lines); Proc = $pcRec.Proc }
}

function Test-ProbeWalkFull {
    # a window of an account/rateLimits/read reply at 100% or more
    param($Node)
    if ($null -eq $Node -or $Node -is [string]) { return $false }
    if ($Node -is [System.Management.Automation.PSCustomObject]) {
        foreach ($p in $Node.PSObject.Properties) {
            if ($p.Name -eq 'usedPercent' -and $null -ne $p.Value -and [double]$p.Value -ge 100) { return $true }
            if (Test-ProbeWalkFull $p.Value) { return $true }
        }
        return $false
    }
    if ($Node -is [System.Collections.IEnumerable]) { foreach ($i in $Node) { if (Test-ProbeWalkFull $i) { return $true } } }
    return $false
}

function Set-ProbeWalkFull {
    # every window that has a percent at 100; how many there were
    param($Node)
    $n = 0
    if ($null -eq $Node -or $Node -is [string]) { return 0 }
    if ($Node -is [System.Management.Automation.PSCustomObject]) {
        foreach ($p in $Node.PSObject.Properties) {
            if ($p.Name -eq 'usedPercent' -and $null -ne $p.Value) { $p.Value = 100; $n++ } else { $n += Set-ProbeWalkFull $p.Value }
        }
        return $n
    }
    if ($Node -is [System.Collections.IEnumerable]) { foreach ($i in $Node) { $n += Set-ProbeWalkFull $i } }
    return $n
}

function Test-ProbeExpect {
    # what the case says the probe must have found; $null when it did, else why not
    param([string]$Case, $Run)
    $a = $Run.Answer
    $said = "Allowed=$($a.Allowed) Limited=$($a.Limited) Overloaded=$($a.Overloaded) Auth=$($a.Auth) Error='$($a.Error)' Stopped='$($Run.Proc.Stopped)'"
    $ok = switch -Regex ($Case) {
        'limited$' { [bool]$a.Limited; break }
        'allowed$' { [bool]$a.Allowed; break }
        'logged-out$' { [bool]$a.Auth; break }
        'offline$' { -not ($a.Allowed -or $a.Limited -or $a.Auth -or $a.Overloaded); break }
        'timeout$' { [bool]$Run.Proc.Stopped; break }
        default { $true }
    }
    if ($ok) { return $null }
    return "PowerShell's probe did not find what '$Case' is: $said"
}

function Save-ProbeFixture {
    # the scrubbed doc, checked once more for what is left, then the file
    param($Doc, [string]$Path, $Known, [switch]$Force)
    $text = Format-ProbeFixture $Doc
    $leaks = @(Get-ProbeLeaks $text $Known)
    if ($leaks.Count) { throw "the scrub left: $($leaks -join '; ') - nothing written" }
    if ((Test-Path -LiteralPath $Path) -and -not $Force) { throw "$Path exists (-Force to replace it)" }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Path) -Force
    [System.IO.File]::WriteAllText($Path, $text, $script:PcUtf8)
}

function Invoke-ProbeCapture {
    param([string]$Case, $Box, [string]$ConfigDir, [string]$Cwd, [string]$Model, [string]$RunModel, [string]$From, [string]$OutDir, [switch]$Real, [switch]$Force, [string[]]$SetEnv)
    $c = $script:PcCases[$Case]
    if (-not $c) { throw "no such case '$Case' (-List shows them)" }
    if (-not $OutDir) { $OutDir = Join-Path (Join-Path $script:PcTests 'fixtures') 'probe' }
    $path = Join-Path $OutDir "$Case.json"
    $paths = @{}
    foreach ($p in @(@($Cwd, 'C:/standin/work'), @($ConfigDir, 'C:/standin/config'), @($script:PcRoot, 'C:/standin/repo'))) { if ($p[0]) { $paths[[string]$p[0]] = $p[1] } }
    $known = @(Get-ProbeKnown $paths)
    $st = New-ProbeScrubState
    $clean = { param($s) ConvertTo-ProbeScrubbed ([string]$s) $st $known }

    if ($c.Kind -eq 'made') {
        if (-not $From) { $From = Join-Path (Join-Path (Join-Path $script:PcTests 'fixtures') 'appserver') 'account_rateLimits_read.json' }
        $reply = [System.IO.File]::ReadAllText($From, $script:PcUtf8) | ConvertFrom-Json
        if (-not (Set-ProbeWalkFull $reply)) { throw "$From has no window with a usedPercent to raise" }
        $doc = [pscustomobject]@{ provider = $c.Provider; lines = @(& $clean (ConvertTo-ProbeJson $reply)); stderr = ''; exitCode = 0; stopped = $null; made = $true }
        Save-ProbeFixture $doc $path $known -Force:$Force
        return $path
    }

    if ($Box) { $known = @(Get-ProbeKnown ($paths + @{ ([string]$Box.Root) = 'C:/standin/box' })) }

    $exe = Find-ChatqExe $c.Provider
    if (-not $exe) { throw "no $($c.Provider) CLI found" }
    $standIn = $false
    try { $standIn = [string]::Equals([System.IO.Path]::GetDirectoryName([System.IO.Path]::GetFullPath($exe)), [System.IO.Path]::GetFullPath($script:PcTests), [StringComparison]::OrdinalIgnoreCase) } catch {}
    if (-not $standIn -and -not $Real) {
        Write-Host "HAND $Case : run with -Real ($exe)"
        return $null
    }
    $home0 = Get-ChatqHomeDir $c.Provider $ConfigDir

    $envSet = @{}
    foreach ($kv in @($SetEnv)) {
        if (-not $kv) { continue }
        $i = $kv.IndexOf('=')
        if ($i -lt 1) { throw "-SetEnv wants NAME=value, not '$kv'" }
        $envSet[$kv.Substring(0, $i)] = $kv.Substring($i + 1)
    }
    $saved = @{}
    foreach ($k in $envSet.Keys) { $saved[$k] = [Environment]::GetEnvironmentVariable($k); [Environment]::SetEnvironmentVariable($k, $envSet[$k]) }
    try {
        if ($c.Kind -eq 'appserver') {
            $r = Invoke-ChatqCodexRpc -Method 'account/rateLimits/read' -CodexHome $home0 -TimeoutSec 15
            if (-not $r.Ok -or $null -eq $r.Results[0]) { throw "codex app-server gave no reply: $($r.Why)" }
            $reply = $r.Results[0]
            if (-not (Test-ProbeWalkFull $reply) -and -not $Force) { throw 'the account has no window at 100% (-Case codex-appserver-made raises the recorded reply)' }
            $doc = [pscustomobject]@{ provider = $c.Provider; lines = @(& $clean (ConvertTo-ProbeJson ([ordered]@{ result = $reply }))); stderr = ''; exitCode = 0; stopped = $null; made = $false }
            Write-Host "PowerShell's own client read the account: $($r.Ms) ms"
        }
        else {
            $job = [pscustomobject]@{ cwd = $Cwd; home = $ConfigDir; model = $Model; runModel = $RunModel }
            $run = Invoke-ProbeRun $c.Provider $job
            $a = $run.Answer
            Write-Host "PowerShell's probe: Allowed=$($a.Allowed) Limited=$($a.Limited) Overloaded=$($a.Overloaded) Auth=$($a.Auth) Error='$($a.Error)' Until=$($a.Until) (CLI runs: $($run.Calls))"
            if (-not $run.Calls) { throw "the probe answered with no CLI run ($($a.Error)$($a.Detail)); this case is a CLI's own output" }
            $bad = Test-ProbeExpect $Case $run
            if ($bad -and -not $Force) { throw $bad }
            $doc = [pscustomobject]@{
                provider = $c.Provider; lines = @($run.Lines | ForEach-Object { & $clean $_ }); stderr = (& $clean $run.Proc.StdErr)
                exitCode = [int]$run.Proc.ExitCode; stopped = $run.Proc.Stopped; made = $false
            }
        }
    }
    finally { foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) } }
    Save-ProbeFixture $doc $path $known -Force:$Force
    return $path
}

# dot-sourced (tests/sections/native-step.ps1 does, inside a block of its own):
# the functions above are what it came for
if ($MyInvocation.InvocationName -eq '.') { return }
. (Join-Path $PSScriptRoot 'real-kit.ps1')

if ($List) {
    foreach ($k in $script:PcCases.Keys) { Write-Host ("{0} : {1}" -f $k, $script:PcCases[$k].What) }
    exit 0
}
if (-not $Case) { Write-Host 'probe-capture: -Case <name> (-List shows them)'; exit 1 }
$box = $null
$code = 0
try {
    if (-not $script:PcCases[$Case]) { throw "no such case '$Case' (-List shows them)" }
    if ($script:PcCases[$Case].Kind -ne 'made') {
        # the tool, as a copy with a data/ of its own, loaded the way a test
        # loads it - here, in the script's scope, where its functions and
        # variables are the probe's to find
        $box = New-RealSandbox -Name $Case -Script 'probe-capture'
        $envWas = @{}
        foreach ($n in 'CHATQ_WATCHER', 'CHATQ_ALLPARTS', 'CHATQ_NOFRONT', 'CHATQ_NOTRAY', 'CHATQ_CLOAK') { $envWas[$n] = [Environment]::GetEnvironmentVariable($n); [Environment]::SetEnvironmentVariable($n, '1') }
        foreach ($n in 'CHATQ_CHATQD', 'CHATQ_ENGINE', 'CHATQ_RUST_HOST', 'CHATQ_OVERLAY', 'CHATQ_ROLE') { $envWas[$n] = [Environment]::GetEnvironmentVariable($n); [Environment]::SetEnvironmentVariable($n, $null) }
        try { . (Join-Path $box.Tool 'Chat-Session-Agent-Mk5.ps1') }
        finally { foreach ($n in $envWas.Keys) { [Environment]::SetEnvironmentVariable($n, $envWas[$n]) } }
    }
    $out = Invoke-ProbeCapture -Case $Case -Box $box -ConfigDir $ConfigDir -Cwd $Cwd -Model $Model -RunModel $RunModel -From $From -OutDir $OutDir -Real:$Real -Force:$Force -SetEnv $SetEnv
    if ($out) { Write-Host "wrote $out" }
}
catch {
    Write-Host ("probe-capture: " + ($_.Exception.Message -replace '\s+', ' '))
    $code = 1
}
finally { if ($box) { Remove-Item -LiteralPath $box.Root -Recurse -Force -EA SilentlyContinue } }
exit $code
