<#
Smoke test of tests/live/real-kit.ps1 (the kit for the real-CLI live scripts).
Stands in for nothing in TESTING.md by itself: it proves the kit's pieces work
before the real-<topic> scripts lean on them.

    powershell -NoProfile -File tests\live\real-smoke.ps1 [-Only smoke.1] [-List] [-Real]
    pwsh       -NoProfile -File tests/live/real-smoke.ps1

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
