# tests/vectors/overlay-config-refused.ps1: native/vectors/overlay-config-refused.json,
# what a context's Config holds after Get-ChatOverlayConfig (src/overlay-data.ps1)
# fails on a config it refuses. No Rust replays it: it settles what the
# host keeps, for the Rust host to copy (native/SPEC.md section 7).
#
# input.text is config.json's object as text, handed to the function as
# -Cfg. Each way of calling it runs in a runspace of its own, so no try of
# the engine's is on its stack, at the host's $ErrorActionPreference
# (Continue):
#   bare     $Ctx.Config = Get-ChatOverlayConfig, no try anywhere
#   try      the same inside a try
#   called   inside a function called from a try: a reload in
#            Invoke-ChatOverlayCycle, under Invoke-ChatOverlayCollectLoop's
#   literal  New-ChatOverlayContext's hashtable literal, no try
#   hosted   the literal called from a try: the host's start
# The answer is each way's: new, null or old (what Config holds after),
# threw (the error reached the catch, Config untouched), or for the
# literals none (no context made).

# what each way runs: $Text is the input, the last line says what it held
$script:OverlayConfigRefusedWays = [ordered]@{
    bare    = @'
param($Text)
$Ctx = @{ Config = 'old' }
$Ctx.Config = Get-ChatOverlayConfig (ConvertFrom-Json $Text)
if ($null -eq $Ctx.Config) { 'null' } elseif ($Ctx.Config -is [string]) { 'old' } else { 'new' }
'@
    try     = @'
param($Text)
$Ctx = @{ Config = 'old' }
try { $Ctx.Config = Get-ChatOverlayConfig (ConvertFrom-Json $Text) } catch { 'threw'; return }
if ($null -eq $Ctx.Config) { 'null' } elseif ($Ctx.Config -is [string]) { 'old' } else { 'new' }
'@
    called  = @'
param($Text)
function Step($C, $T) { $C.Config = Get-ChatOverlayConfig (ConvertFrom-Json $T) }
$Ctx = @{ Config = 'old' }
try { Step $Ctx $Text } catch { 'threw'; return }
if ($null -eq $Ctx.Config) { 'null' } elseif ($Ctx.Config -is [string]) { 'old' } else { 'new' }
'@
    literal = @'
param($Text)
function New-Ctx($T) { return @{ Cycle = 0; Config = (Get-ChatOverlayConfig (ConvertFrom-Json $T)); Verbs = @() } }
$Ctx = 'old'
$Ctx = New-Ctx $Text
if ($null -eq $Ctx) { 'none' } elseif ($Ctx -is [string]) { 'old' } elseif ($null -eq $Ctx.Config) { 'null' } else { 'new' }
'@
    hosted  = @'
param($Text)
function New-Ctx($T) { return @{ Cycle = 0; Config = (Get-ChatOverlayConfig (ConvertFrom-Json $T)); Verbs = @() } }
$Ctx = 'old'
try { $Ctx = New-Ctx $Text } catch { 'threw'; return }
if ($null -eq $Ctx) { 'none' } elseif ($Ctx -is [string]) { 'old' } elseif ($null -eq $Ctx.Config) { 'null' } else { 'new' }
'@
}

function Invoke-NvOverlayConfigRefusedWay {
    # one way, in a fresh runspace holding the functions it calls; a script
    # the error ends as a whole is threw
    param([string]$Text, [string]$Way)
    $iss = [System.Management.Automation.Runspaces.InitialSessionState]::CreateDefault2()
    foreach ($fn in 'Get-ChatOverlayConfig', 'Get-ChatqAutoContinue', 'Get-ChatqAutoContinueCrash', 'Get-ChatField', 'Get-ChatqUsageAlertConfig', 'ConvertTo-ChatqUsageThresholds') {
        $iss.Commands.Add((New-Object System.Management.Automation.Runspaces.SessionStateFunctionEntry $fn, (Get-Item "function:$fn").Definition))
    }
    $iss.Variables.Add((New-Object System.Management.Automation.Runspaces.SessionStateVariableEntry 'ChatqIsWindows', $true, ''))
    $iss.Variables.Add((New-Object System.Management.Automation.Runspaces.SessionStateVariableEntry 'ChatIsMac', $false, ''))
    $rs = [System.Management.Automation.Runspaces.RunspaceFactory]::CreateRunspace($iss)
    $ps = [System.Management.Automation.PowerShell]::Create()
    try {
        $rs.Open()
        $ps.Runspace = $rs
        $null = $ps.AddScript($script:OverlayConfigRefusedWays[$Way]).AddArgument($Text)
        $out = @(try { $ps.Invoke() } catch { 'threw' })
        if ($out.Count -ne 1) { return "$($out.Count) outputs" }
        return [string]$out[0]
    }
    finally {
        $ps.Dispose()
        $rs.Dispose()
    }
}

Register-NvVector -Name 'overlay-config-refused' -About 'What $Ctx.Config holds after Get-ChatOverlayConfig (src/overlay-data.ps1) fails on a config it refuses, called five ways, each in a runspace of its own: bare, in a try, in a function called from a try (a reload under Invoke-ChatOverlayCollectLoop), in New-ChatOverlayContext''s hashtable literal, and that literal called from a try (the host''s start). Each answer is new, null, old, threw (the catch ran, Config untouched) or none (no context made).' -Cases {
    foreach ($c in @(
            @('a config it takes', '{"overlay": {"width": 500}}'),
            @('width as a word', '{"overlay": {"width": "wide"}}'),
            @('opacity a list of two', '{"overlay": {"opacity": [0.5, 0.6]}}'),
            @('theme an empty list', '{"overlay": {"theme": []}}'),
            @('autoContinue an empty list', '{"autoContinue": []}'))) {
        [ordered]@{ name = $c[0]; input = [ordered]@{ text = $c[1] } }
    }
} -Expect {
    param($In, $Name)
    $ocrOut = [ordered]@{}
    foreach ($w in @($script:OverlayConfigRefusedWays.Keys)) {
        $ocrOut[$w] = Invoke-NvOverlayConfigRefusedWay ([string]$In.text) $w
    }
    return $ocrOut
}
