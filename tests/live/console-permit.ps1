<#
Stands in for the by-hand step "A permission prompt answered at the PC"
(docs/testing-by-hand.md): a queued run's tool call allowed and denied in the
Queue window, and the panel's own word of it. No eyes, mouse or keyboard: the
real `chatq-overlay.exe --console`, cloaked and never in front, driven by
CHATQ_CONSOLE_DRIVE, against the real bridge (the same exe as `chatqd permit`)
which is asked over its stdin as Claude Code asks it. What the bridge answers on
its stdout is the proof: it takes an allow only sealed with the phone's key.

  powershell -File tests\live\console-permit.ps1 [-Only permit.allow] [-List] [-Exe <chatq-overlay.exe>]

Every run is on a sandbox under data\live\console-permit\: a made-up phone key,
sealed for this user, and no phone, push or claude. This script stands in for
the watcher: it writes the job and the .sent.json the watcher writes once the
phone has been told.

permit.allow   the call is shown whole; one Allow asks and allows nothing, the second allows
permit.deny    one Deny denies; the bridge tells Claude so
permit.nokey   no phone paired: the answer is refused, the bridge still waits
permit.panel   the panel says a run asks, and See it asks for the Queue window at its job

Stays by hand: a real Claude run that meets a prompt, a real click, the look.
Pictures for a look: shots\ in each sandbox. Exit code = the number of FAIL lines.
#>
param([string[]]$Only, [switch]$List, [string]$Exe)
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')
. (Join-Path $PSScriptRoot 'console-kit.ps1')

$script:PmJob = '20261216-101500-4f0c'
$script:PmCommand = 'git push origin main'

# a sandbox with a running job that can ask, and a phone's key unless -NoPhone
function New-PmBox([string]$Box, [switch]$NoPhone) {
    $null = New-ConsoleSandbox $Box
    $reply = @{ on = $false }
    if (-not $NoPhone) {
        $key = [Convert]::ToBase64String([byte[]](1..32)).TrimEnd('=').Replace('+', '-').Replace('/', '_')
        $sealed = ConvertFrom-SecureString (ConvertTo-SecureString $key -AsPlainText -Force)
        $reply = @{ on = $true; key = @{ value = $sealed; protected = $true } }
    }
    Write-ConsoleUtf8 (Join-Path $script:CS.Data 'config.json') (ConvertTo-Json @{ reply = $reply } -Depth 5)
    New-ConsoleJob @{ id = $script:PmJob; seq = 12; kind = 'prompt'; provider = 'claude'; title = 'Fix the login'; cwd = $script:CS.Data; state = 'running'; runId = 'run1'
        sessionId = $script:CS.Sid; createdAt = [datetime]::UtcNow.ToString('o'); startedAt = [datetime]::UtcNow.ToString('o') } 'fix it'
    Write-ConsoleSnap
}

# the bridge, up and asked about one Bash call; the request sent on, as the watcher does. Returns it with the request's name
function Start-PmBridge {
    $psi = [Diagnostics.ProcessStartInfo]::new($script:ConsoleExe, ('permit --root "{0}" --job {1} --run run1' -f $script:CS.Base, $script:PmJob))
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $b = [Diagnostics.Process]::Start($psi)
    $script:ConsoleStarted.Add($b)
    $input1 = @{ command = "$script:PmCommand`necho done"; description = 'Push the release' }
    $ask = @{ jsonrpc = '2.0'; id = 7; method = 'tools/call'; params = @{ name = 'decide'; arguments = @{ tool_name = 'Bash'; input = $input1; tool_use_id = 'toolu_7' } } }
    $bytes = [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json $ask -Depth 8 -Compress) + "`n")
    $b.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
    $b.StandardInput.BaseStream.Flush()
    $dir = Join-Path $script:CS.Data "permit\$script:PmJob"
    $null = Wait-ConsoleFor { @(Get-ChildItem -LiteralPath $dir -Filter '*.req.json' -ErrorAction SilentlyContinue).Count -eq 1 } 10000
    $f = @(Get-ChildItem -LiteralPath $dir -Filter '*.req.json')[0]
    $req = [IO.File]::ReadAllText($f.FullName) | ConvertFrom-Json
    # pwsh 7 reads the stamp as a date
    $until = if ($req.until -is [datetime]) { $req.until.ToUniversalTime().ToString('o') } else { [string]$req.until }
    Write-ConsoleUtf8 (Join-Path $dir "$($req.rid).sent.json") (ConvertTo-Json @{ v = 1; rid = $req.rid; aid = 'klmnopqrst'; until = $until })
    [pscustomobject]@{ P = $b; Rid = [string]$req.rid; Dir = $dir; Ans = (Join-Path $dir "$($req.rid).ans.json"); Line = $b.StandardOutput.ReadLineAsync() }
}

# the bridge's verdict on the call, $null while it still waits after $Ms
function Get-PmVerdict($B, [int]$Ms = 5000) {
    if (-not (Wait-ConsoleFor { $B.Line.IsCompleted } $Ms)) { return $null }
    (($B.Line.Result | ConvertFrom-Json).result.content[0].text) | ConvertFrom-Json
}

# the console open at the job, the request on show
function Open-PmConsole {
    $p = Start-ConsoleProc
    $null = Wait-ConsoleUi $p
    Send-ConsoleLine $p "job $script:PmJob"
    $null = Wait-ConsoleFor { (Get-ConsoleText 'job-lines') -like '*Allow once*' } 10000
    # an answer is not taken in the first moment after the buttons came
    Start-Sleep -Milliseconds 1200
    $p
}
function Save-PmPicture($P, [string]$Name) {
    $shots = Join-Path $script:CS.Base 'shots'
    New-Item -ItemType Directory -Force $shots | Out-Null
    (Save-LiveCapture ([ConsoleWin]::Of($P.Id)).ToInt64() (Join-Path $shots "$Name.png")).Dispose()
}

Add-ConsoleScenario 'permit.allow' 'the call shown whole, one Allow asks and allows nothing, the second allows it at the bridge' {
    $id = 'permit.allow'
    New-PmBox 'allow'
    $b = Start-PmBridge
    $p = Open-PmConsole
    $jobs = Get-ConsoleText 'jobs'
    Assert-Console $id ($jobs -like '*needs you - Bash, until *') "the job says it waits: $jobs"
    $lines = Get-ConsoleText 'job-lines'
    Assert-Console $id ($lines -like "*$script:PmCommand*" -and $lines -like '*echo done*' -and $lines -like '*Push the release*') "the whole call is shown: $($lines -replace "`n", ' / ')"
    Save-PmPicture $p 'asks'
    Send-ConsoleDrive "click permit:allow=$($b.Rid):$script:PmJob"
    $status = Get-ConsoleText 'status'
    Assert-Console $id ($status -eq 'allow Bash for #12? Click Allow again within 5 s' -and -not [IO.File]::Exists($b.Ans)) "one click only asks: $status"
    Save-PmPicture $p 'sure'
    Start-Sleep -Milliseconds 700
    Send-ConsoleDrive "click permit:allow=$($b.Rid):$script:PmJob"
    $v = Get-PmVerdict $b
    Assert-Console $id ($v.behavior -eq 'allow') "the bridge allows the call: $(ConvertTo-Json $v -Compress)"
    $said = Wait-ConsoleFor { (Get-ConsoleText 'status') -eq 'allowed Bash once for #12' } 5000
    $gone = Wait-ConsoleFor { (Get-ConsoleText 'job-lines') -notlike '*Asks to run*' } 5000
    Assert-Console $id ($said -and $gone) "the console says so and its buttons go: $(Get-ConsoleText 'status')"
}

Add-ConsoleScenario 'permit.deny' 'one Deny denies, and Claude is told' {
    $id = 'permit.deny'
    New-PmBox 'deny'
    $b = Start-PmBridge
    $p = Open-PmConsole
    Send-ConsoleDrive "click permit:deny=$($b.Rid):$script:PmJob"
    $v = Get-PmVerdict $b
    Assert-Console $id ($v.behavior -eq 'deny' -and $v.message -eq 'The user denied this. Do not retry it.') "the bridge denies the call: $(ConvertTo-Json $v -Compress)"
    $said = Wait-ConsoleFor { (Get-ConsoleText 'status') -eq 'denied Bash for #12 - Claude is told' } 5000
    Assert-Console $id $said "the console says so: $(Get-ConsoleText 'status')"
}

Add-ConsoleScenario 'permit.nokey' 'with no phone paired nothing is answered, and the bridge still waits' {
    $id = 'permit.nokey'
    New-PmBox 'nokey' -NoPhone
    $b = Start-PmBridge
    $p = Open-PmConsole
    Send-ConsoleDrive "click permit:deny=$($b.Rid):$script:PmJob"
    $said = Wait-ConsoleFor { (Get-ConsoleText 'status') -eq 'not answered - no phone is paired here' } 5000
    $v = Get-PmVerdict $b 1500
    Assert-Console $id ($said -and $null -eq $v -and -not [IO.File]::Exists($b.Ans)) "$(Get-ConsoleText 'status'); answer file $([IO.File]::Exists($b.Ans)), verdict [$v]"
}

Add-ConsoleScenario 'permit.panel' 'the panel says a run asks; See it asks for the Queue window at the job, and answers nothing' {
    $id = 'permit.panel'
    New-PmBox 'bridge'
    $sb = New-LiveSandbox 'panel' -Script 'console-permit'
    # the bridge's sandbox is the panel's from here on
    $script:CS.Base = $sb.Root
    $script:CS.Data = $sb.Data
    New-ConsoleJob @{ id = $script:PmJob; seq = 12; kind = 'prompt'; provider = 'claude'; title = 'Fix the login'; cwd = $sb.Data; state = 'running'; runId = 'run1' } 'fix it'
    $keep = $script:ConsoleKeepSnap
    $script:ConsoleKeepSnap = $false
    try {
        $ov = Start-LiveOverlay $sb -Exe $script:ConsoleExe -State @{ disguise = $true }
        $b = Start-PmBridge
        $key = "permit:$script:PmJob`:$($b.Rid)"
        $u = Wait-LiveUi $ov { param($u) $u.drawn.items -contains $key } 5000
        Assert-Console $id ([bool]$u) "the strip under the tiles has the request: $((Get-LiveUi $ov).drawn.items -join ', ')"
        $null = Send-LiveDrive $ov "hover $key" -SettleMs 1500
        $n = 0
        foreach ($w in @(Get-LiveWindows $ov -Visible)) { $n++; (Save-LiveCapture $w.Hwnd (Join-Path $sb.Shots "window$n.png")).Dispose() }
        $u = Get-LiveUi $ov
        Assert-Console $id ($u.drawn.chip -eq $key) "its card opens under the pointer: $($u.drawn.chip)"
        $null = Send-LiveDrive $ov 'click permit-see' -SettleMs 1500
        $cmd = [string](Read-LiveFile (Join-Path $sb.Data 'overlay-cmd'))
        Assert-Console $id ($cmd -like "*queue-show job:$script:PmJob*") "See it asks for the Queue window at the job: $($cmd.Trim() -replace "`r?`n", ' / ')"
        Assert-Console $id (-not [IO.File]::Exists($b.Ans) -and -not $b.Line.IsCompleted) 'and answers nothing'
    }
    finally { $script:ConsoleKeepSnap = $keep; Stop-LiveAll }
}

exit (Invoke-ConsoleScenarios -Name 'console-permit' -Only $Only -List:$List -Exe $Exe)
