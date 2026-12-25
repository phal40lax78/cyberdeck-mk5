# tests/vectors/live-run.ps1: the live check of a run's command line, asked
# of a real chatqd as live.ps1's are (native/SPEC.md 6.1). Dot-sourced after
# live.ps1 (it uses that file's Invoke-NvLiveExe and Format-NvLiveText) by
# tests/vectors.ps1 -Live and tests/sections/native.ps1, which run
# Invoke-NvLiveRunChecks beside Invoke-NvLiveChecks.
#
# chatqd vector run-cmdline <job.json>: a run's launch and spawn, natively.
# The job file is {root, ps, job, prompt, files,
# effort}; the CLI is CHATQ_CLAUDE or CHATQ_CODEX. Exit 0 when it ended with
# 0. The check starts fake-cli (native/crates/fake-cli), and a .cmd around
# it, once by Invoke-ChatqJobProcess and once by chatqd, and the
# GetCommandLineW each recorded is the same bytes. Skipped where no
# fake-cli.exe is beside chatqd.exe (cargo build -p fake-cli, same profile).
# Like live.ps1, this file is ASCII: other text is U '\uXXXX'.

function Invoke-NvLiveRunChecks([string]$Exe) {
    # what Invoke-NvLiveChecks answers for one check: @{ name; ok; detail },
    # nothing where it is skipped
    $name = 'run command line: the bytes a CLI is given as GetCommandLineW, started by Invoke-ChatqJobProcess and by chatqd, fake-cli and a .cmd around it'
    try {
        $r = Get-NvLiveRunLine $Exe
        if ($r.Skip) { Write-Host "  skip  the real chatqd, live: ${name}: $($r.Skip)" -ForegroundColor Yellow; return }
        $misses = @($r.Misses)
        $detail = if ($misses.Count) { "$($misses.Count) of $($r.Cases) differ: $(@($misses | Select-Object -First 3) -join '; ')" } else { "$($r.Cases) cases" }
        @{ name = $name; ok = ($misses.Count -eq 0); detail = $detail }
    }
    catch { @{ name = $name; ok = $false; detail = "threw: $($_.Exception.Message)" } }
}

function Get-NvLiveRunLine([string]$Exe) {
    # One job, launched as the watcher launches it and as chatqd does, each
    # against fake-cli and a .cmd of `@"<fake-cli>" %*`: the recorded
    # GetCommandLineW equal byte for byte. The job is a new Claude chat whose
    # title has a quote, an ampersand, a percent sign, a trailing backslash
    # and Hangul, with an attachment and an effort level, so the line holds
    # --name, --effort and --add-dir. Both launch into this tool's data
    # folder, so the paths in the line are the same.
    $fake = Join-Path (Split-Path -Parent $Exe) 'fake-cli.exe'
    if (-not (Test-Path -LiteralPath $fake)) { return @{ Skip = "no fake-cli.exe beside $Exe (cargo build -p fake-cli, same profile)" } }
    function Get-ChatqCliVersion { param([string]$Exe, [switch]$Fresh) $null }
    $ps = (Get-Process -Id $PID).Path
    $utf8 = New-Object System.Text.UTF8Encoding $false
    $work = Join-Path $script:ChatqData ('live-run-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
    $null = New-Item -ItemType Directory -Path $work -Force
    $id = 'liverunline'
    $asideEnv = @{}
    foreach ($n in 'CHATQ_CLAUDE', 'FAKE_RECORD', 'FAKE_SCRIPT') { $asideEnv[$n] = [Environment]::GetEnvironmentVariable($n) }
    try {
        $wrapper = Join-Path $work 'fake-cli.cmd'
        [IO.File]::WriteAllText($wrapper, "@`"$fake`" %*`r`n", (New-Object System.Text.ASCIIEncoding))
        $attach = Join-Path $work 'a b.txt'
        $fixture = [ordered]@{
            root = [string]$script:ChatRoot; ps = $ps; prompt = (U 'Fix the build \u2014 \uD55C\uAE00.'); files = @($attach); effort = 'high'
            job = [ordered]@{
                provider = 'claude'; kind = 'new'; id = $id; seq = 9; title = (U 'Say "hi" & 100% a\\ \uD55C\uAE00 end\\')
                sessionId = '33333333-3333-4333-8333-333333333333'; mode = 'default'; modeAtQueue = $null; runModel = 'sonnet'
                home = (Join-Path $work 'home'); cwd = $work; network = $false; sandbox = $null; sandboxUnknown = $null; path = (Join-Path $work 'chat.jsonl')
            }
        }
        $jobFile = Join-Path $work 'job.json'
        [IO.File]::WriteAllText($jobFile, (ConvertTo-Json -InputObject $fixture -Depth 6), $utf8)
        $fx = [IO.File]::ReadAllText($jobFile, $utf8) | ConvertFrom-Json
        $files = @([pscustomobject]@{ FullName = [string]$fx.files[0]; Extension = '.txt' })
        $carry = [pscustomobject]@{ Ultracode = $false; Effort = [string]$fx.effort }
        $cases = @(foreach ($cli in @(@{ Label = 'fake-cli'; Path = $fake }, @{ Label = 'fake-cli.cmd'; Path = $wrapper })) {
                @{ Label = $cli.Label; Path = $cli.Path }
            })
        $misses = @(foreach ($c in $cases) {
                $recPs = Join-Path $work "ps-$($c.Label)"
                $recNative = Join-Path $work "native-$($c.Label)"
                [Environment]::SetEnvironmentVariable('CHATQ_CLAUDE', $c.Path)
                [Environment]::SetEnvironmentVariable('FAKE_RECORD', $recPs)
                $launch = New-ChatqRunLaunch $fx.job ([string]$fx.prompt) $files $null $carry
                if ($launch.Out) { "$($c.Label): the launch refused: $($launch.Out.reason)"; continue }
                $plan = [pscustomobject]@{ Job = $fx.job; Launch = $launch; Permit = $null; Cancel = (Join-Path $work 'none.cancel') }
                $ran = Invoke-ChatqJobProcess (New-ChatqWatchState) $plan
                if (-not $ran.Proc -or $ran.Proc.ExitCode -ne 0) { "$($c.Label): Invoke-ChatqJobProcess ended with $(if ($ran.Proc) { $ran.Proc.ExitCode } else { 'no process' })"; continue }
                [Environment]::SetEnvironmentVariable('FAKE_RECORD', $recNative)
                $r = Invoke-NvLiveExe $Exe @('vector', 'run-cmdline', $jobFile)
                if ($r.Code -ne 0) { "$($c.Label): chatqd exit $($r.Code), stderr $(Format-NvLiveText $r.Err)"; continue }
                $want = [IO.File]::ReadAllBytes((Join-Path $recPs 'cmdline.bin'))
                $got = [IO.File]::ReadAllBytes((Join-Path $recNative 'cmdline.bin'))
                $text = [Text.Encoding]::Unicode.GetString($want)
                if ($text -notlike '*--session-id*--name*--effort high*--add-dir*') { "$($c.Label): the line PowerShell gave is not a run's: $(Format-NvLiveText $text)"; continue }
                if ([Convert]::ToBase64String($want) -cne [Convert]::ToBase64String($got)) {
                    $at = 0
                    while ($at -lt [Math]::Min($want.Length, $got.Length) -and $want[$at] -eq $got[$at]) { $at++ }
                    $u = [Math]::Max(0, [int][Math]::Floor($at / 2) - 20)
                    $other = [Text.Encoding]::Unicode.GetString($got)
                    "$($c.Label): $($want.Length) bytes from PowerShell, $($got.Length) from chatqd, the first difference at byte $at; PowerShell from unit ${u}: $(Format-NvLiveText $text.Substring($u, [Math]::Min(40, $text.Length - $u))), chatqd $(Format-NvLiveText $other.Substring([Math]::Min($u, $other.Length), [Math]::Max(0, [Math]::Min(40, $other.Length - $u))))"
                }
            })
        @{ Cases = $cases.Count; Misses = $misses }
    }
    finally {
        foreach ($n in $asideEnv.Keys) { [Environment]::SetEnvironmentVariable($n, $asideEnv[$n]) }
        Remove-Item -LiteralPath $work -Recurse -Force -EA SilentlyContinue
        Remove-Item -LiteralPath (Join-Path $script:ChatqLogDir "$id.jsonl") -Force -EA SilentlyContinue
        foreach ($n in "run-$id.stdin", "run-$id.err") { Remove-Item -LiteralPath (Join-Path (Join-Path $script:ChatqData 'native') $n) -Force -EA SilentlyContinue }
    }
}
