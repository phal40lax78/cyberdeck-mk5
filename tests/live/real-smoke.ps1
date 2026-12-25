<#
Smoke test of tests/live/real-kit.ps1 (the kit for the real-CLI live scripts).
Stands in for nothing in TESTING.md by itself: it proves the kit's pieces work
before the real-<topic> scripts lean on them.

    powershell -NoProfile -File tests\live\real-smoke.ps1 [-Only smoke.1] [-List] [-Real]
    pwsh       -NoProfile -File tests/live/real-smoke.ps1

  smoke.1  a sandbox (data/live/real-smoke/queue), the stub claude
           (tests/fake-claude.cmd) answering a queued prompt through the
           existing PowerShell path (chatq -> Invoke-ChatqJob -> Invoke-ChatqRun)
           in a child that loaded the sandbox's copy of the tool; the job's state,
           the argv/stdin the stub saw and the watcher/alerts logs are read back.
  smoke.2  the -Real gate prints HAND without -Real (and takes the real branch
           with it - which here only reports, nothing is run).
  smoke.3  the loopback fake ntfy answers a GET with its body and records a POST.
  smoke.4  Get-RealVsCodeCli detects (never launches).

Nothing real is run, -Real included: smoke.2's real branch only prints.
Artifacts stay under data/live/real-smoke/. The exit code is the number of FAIL
lines.
#>
param([string[]]$Only, [switch]$List, [switch]$Real)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'real-kit.ps1')

$S = [ordered]@{}

$S['smoke.1'] = @{ What = 'sandbox + stub claude answers a queued prompt through the PowerShell path; its logs read back'; Run = {
        $sb = New-RealSandbox 'queue'
        Use-RealStubs $sb
        $null = Set-RealSeams $sb
        $chat = New-RealChat $sb -Title 'Smoke chat' -Prompts @('first prompt')
        $rec = Join-Path $sb.Out 'fake-record'
        $null = New-Item -ItemType Directory -Path $rec -Force
        $prompt = 'smoke prompt from real-smoke'
        # the queue lock held, as a running watcher holds it: chatq queues and starts none
        $cmd = @"
`$null = New-Item -ItemType Directory -Path `$script:ChatqData -Force
`$lk = [System.IO.File]::Open(`$script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { chatq '$($chat.Id)' -Prompt '$prompt' *> `$null } finally { `$lk.Dispose() }
`$j = @(Get-ChatqJobs)[-1]
`$W = New-ChatqWatchState
Invoke-ChatqJob `$W (Find-ChatqJob `$j.id)
`$j = Find-ChatqJob `$j.id
'RESULT ' + (@{ id = [string]`$j.id; state = [string]`$j.state; reason = [string]`$j.result.reason; session = [string]`$j.sessionId; data = [string]`$script:ChatqData } | ConvertTo-Json -Compress)
"@
        $r = Invoke-RealPs $sb 'queue-run' $cmd -TimeoutSec 180 -Env @{ FAKE_RECORD = $rec }
        $m = [regex]::Match($r.Out, 'RESULT (\{.*\})')
        $res = if ($m.Success) { $m.Groups[1].Value | ConvertFrom-Json } else { $null }
        $detail = if ($res) { "state=$($res.state) reason=$($res.reason)" } else { "no RESULT line; exit $($r.Exit) timedOut=$($r.TimedOut) err: $(($r.Err -replace '\s+', ' ').Trim()) out: $(($r.Out -replace '\s+', ' ').Trim())" }
        $ok = Assert-RealCheck 'smoke.1' ($null -ne $res -and $res.state -eq 'done' -and $res.session -eq $chat.Id) "the queued job ended done on the stub ($detail)"
        $argvP = Join-Path $rec 'argv.txt'
        $inP = Join-Path $rec 'stdin.bin'
        $argv = if (Test-Path -LiteralPath $argvP) { [System.IO.File]::ReadAllText($argvP) } else { '' }
        $stdin = if (Test-Path -LiteralPath $inP) { [System.IO.File]::ReadAllText($inP) } else { '' }
        $null = Assert-RealCheck 'smoke.1' ($argv -match [regex]::Escape($chat.Id) -and $stdin -match [regex]::Escape($prompt)) "the stub was resumed on the chat and read the prompt (argv $(if ($argv) { 'recorded' } else { 'missing' }), stdin $(if ($stdin) { 'recorded' } else { 'missing' }))"
        $alerts = Join-Path (Join-Path $sb.Data 'logs') 'alerts.log'
        $log = if (Test-Path -LiteralPath $alerts) { [System.IO.File]::ReadAllText($alerts) } else { '' }
        $null = Assert-RealCheck 'smoke.1' ($log -match "`tstarted`t" -and $log -match "`tdone`t") 'alerts.log in the sandbox shows started and done'
        $seamLog = Join-Path $sb.Capture 'seams.log'
        $seen = if (Test-Path -LiteralPath $seamLog) { [System.IO.File]::ReadAllText($seamLog) } else { '' }
        $inside = $res -and ([string]$res.data).StartsWith($sb.Root, [StringComparison]::OrdinalIgnoreCase)
        $null = Assert-RealCheck 'smoke.1' ($inside -and $seen -match "(?m)^toast`t") "the run's data folder is the sandbox's ($($res.data)) and its toast went to the seam capture, not the screen"
    } }

$S['smoke.2'] = @{ What = 'the -Real gate prints HAND without -Real'; Run = {
        $go = Assert-RealGate 'smoke.2' 'claude -p "hello" against the real model'
        if ($go) {
            # the real call would go here; the smoke test never makes one
            Write-RealHand 'smoke.2' '-Real given: the real branch is taken (the smoke test has no real call to make)'
        }
        else { $null = Assert-RealCheck 'smoke.2' $true 'the gate refused without -Real and the caller skipped the real part' }
    } }

$S['smoke.3'] = @{ What = 'loopback fake ntfy: a GET answered with its body, a POST recorded'; Run = {
        $line = '{"id":"a1","event":"message","topic":"t","message":"hello"}'
        $f = Start-RealFakeNtfy -Body $line
        try {
            $w = New-Object System.Net.WebClient
            $w.Encoding = [System.Text.Encoding]::UTF8
            $got = $w.DownloadString("$($f.Base)/t/json?poll=1")
            $up = $w.UploadString("$($f.Base)/t", 'POST', 'posted text')
            Set-RealFakeNtfyBody $f '{"id":"a2"}'
            $got2 = $w.DownloadString("$($f.Base)/t/json")
            $ok = $got -eq $line -and $got2 -eq '{"id":"a2"}' -and $f.Requests.Count -eq 3 -and $f.Requests[1].Method -eq 'POST' -and $f.Requests[1].Body -eq 'posted text'
            $null = Assert-RealCheck 'smoke.3' $ok "GET body $($got.Length) bytes, POST recorded ($($f.Requests.Count) requests: $($f.Seen -join ' | '))"
        }
        finally { Stop-RealFakeNtfy $f }
    } }

$S['smoke.4'] = @{ What = 'Get-RealVsCodeCli detects the code CLI without launching it'; Run = {
        $c = Get-RealVsCodeCli
        $null = Assert-RealCheck 'smoke.4' ($null -ne $c -and ($c.Found -eq ($null -ne $c.Path))) "found=$($c.Found) from=$($c.From) path=$($c.Path) version=$($c.Version) running=$($c.Running)"
    } }

exit (Invoke-RealScenarios -Name 'real-smoke' -Scenarios $S -Only $Only -List:$List -Real:$Real)
