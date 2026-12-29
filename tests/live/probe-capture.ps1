<#
The fixtures of what a claude or codex probe prints, for the native
probe's vectors (Tier 1 S69):

  powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\probe-capture.ps1 -Case codex-appserver-made [-From <file>] [-Force]
  powershell -File tests\live\probe-capture.ps1 -List

PowerShell's probe and app-server client went with the watcher, and no exe
verb hands back what a CLI printed: only the made case still writes (a recorded
app-server reply raised to 100%, scrubbed by tests/live/probe-scrub.ps1). The
other cases say HAND without -Real and are refused with it. The made file goes
to tests/fixtures/probe/<case>.json:

  { "provider", "lines", "stderr", "exitCode" }   "lines" are stdout's, one
  each; "stopped" ("timeout") is there when chatq cut the CLI off, "made" when
  the file is no capture but a recorded reply raised to 100%.

A stand-in under tests/ (CHATQ_CLAUDE / CHATQ_CODEX naming
tests\fake-claude.cmd) is no real CLI and needs no -Real. The tool is loaded
from a copy in data/live/probe-capture (as the tests/live/real-*.ps1 do), so
no real data/ is touched; nothing is written but the fixture and that copy.
Exit code: 0 written (or HAND), 1 refused or failed. Dot-sourced, it only
defines its functions (Invoke-ProbeCapture ...), for the test of it.
Pure ASCII; runs under Windows PowerShell 5.1 and pwsh 7.
#>
param(
    [string]$Case, [switch]$List, [switch]$Real,
    [string]$From, [string]$OutDir, [switch]$Force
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
    'claude-logged-out'      = @{ Provider = 'claude'; Kind = 'probe'; What = 'a logged-out home: junk tokens, or an empty one' }
    'claude-offline'         = @{ Provider = 'claude'; Kind = 'probe'; What = 'the network adapter off' }
    'claude-timeout'         = @{ Provider = 'claude'; Kind = 'probe'; What = 'a CLI cut near 180 s (an unreachable HTTPS_PROXY)' }
    'codex-allowed'          = @{ Provider = 'codex'; Kind = 'probe'; What = 'a Codex that answers (the exec probe)' }
    'codex-logged-out'       = @{ Provider = 'codex'; Kind = 'probe'; What = 'a logged-out home: junk tokens, or an empty one' }
    'codex-offline'          = @{ Provider = 'codex'; Kind = 'probe'; What = 'the network adapter off' }
    'codex-appserver-full'   = @{ Provider = 'codex'; Kind = 'appserver'; What = 'account/rateLimits/read of an account with a full window' }
    'codex-appserver-made'   = @{ Provider = 'codex'; Kind = 'made'; What = 'the recorded reply (-From) raised to 100%, marked made' }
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
    param([string]$Case, $Box, [string]$From, [string]$OutDir, [switch]$Real, [switch]$Force)
    $c = $script:PcCases[$Case]
    if (-not $c) { throw "no such case '$Case' (-List shows them)" }
    if (-not $OutDir) { $OutDir = Join-Path (Join-Path $script:PcTests 'fixtures') 'probe' }
    $path = Join-Path $OutDir "$Case.json"
    $paths = @{ ([string]$script:PcRoot) = 'C:/standin/repo' }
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

    # the override, else the one on PATH: only to name it below
    $exe = [Environment]::GetEnvironmentVariable("CHATQ_$($c.Provider.ToUpperInvariant())")
    if (-not $exe) { $exe = @(Get-Command $c.Provider -CommandType Application -EA SilentlyContinue)[0].Source }
    if (-not $exe) { throw "no $($c.Provider) CLI found" }
    $standIn = $false
    try { $standIn = [string]::Equals([System.IO.Path]::GetDirectoryName([System.IO.Path]::GetFullPath($exe)), [System.IO.Path]::GetFullPath($script:PcTests), [StringComparison]::OrdinalIgnoreCase) } catch {}
    if (-not $standIn -and -not $Real) {
        Write-Host "HAND $Case : run with -Real ($exe)"
        return $null
    }
    throw "PowerShell's probe is gone: '$Case' can no longer be captured here"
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
        # variables are the capture's to find
        $box = New-RealSandbox -Name $Case -Script 'probe-capture'
        $envWas = @{}
        foreach ($n in 'CHATQ_WATCHER', 'CHATQ_ALLPARTS', 'CHATQ_NOFRONT', 'CHATQ_NOTRAY', 'CHATQ_CLOAK') { $envWas[$n] = [Environment]::GetEnvironmentVariable($n); [Environment]::SetEnvironmentVariable($n, '1') }
        foreach ($n in 'CHATQ_CHATQD', 'CHATQ_ENGINE', 'CHATQ_RUST_HOST', 'CHATQ_OVERLAY', 'CHATQ_ROLE') { $envWas[$n] = [Environment]::GetEnvironmentVariable($n); [Environment]::SetEnvironmentVariable($n, $null) }
        try { . (Join-Path $box.Tool 'Chat-Session-Agent-Mk5.ps1') }
        finally { foreach ($n in $envWas.Keys) { [Environment]::SetEnvironmentVariable($n, $envWas[$n]) } }
    }
    $out = Invoke-ProbeCapture -Case $Case -Box $box -From $From -OutDir $OutDir -Real:$Real -Force:$Force
    if ($out) { Write-Host "wrote $out" }
}
catch {
    Write-Host ("probe-capture: " + ($_.Exception.Message -replace '\s+', ' '))
    $code = 1
}
finally { if ($box) { Remove-Item -LiteralPath $box.Root -Recurse -Force -EA SilentlyContinue } }
exit $code
