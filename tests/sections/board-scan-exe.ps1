# tests/sections/board-scan-exe.ps1: dot-sourced by tests/run-tests.ps1 in its
# turn, never on its own - it uses what the runner and the sections before it set.

# --- the phone's board with the overlay closed: the exe's scan -------------
Section 'the board''s scan in the overlay''s exe'

if (-not $suiteOverlay) {
    Write-Host '  skip  board-scan-exe: no -Overlay <chatq-overlay.exe>, so --board-scan is not run' -ForegroundColor Yellow
}
else {
    # a tool, a data folder and homes of this section's own, and a PowerShell
    # of its own to run the exe from: it reads none of this PC's chats
    $bsxDir = Join-Path $sb 'board scan'
    $bsxTool = Join-Path $bsxDir 'tool'
    $bsxHome = Join-Path $bsxDir 'home'
    $bsxClaude = Join-Path $bsxHome '.claude'
    $bsxWork = Join-Path $bsxDir 'work'
    $bsxSide = Join-Path $bsxDir 'side'
    $null = New-Item -ItemType Directory -Path $bsxTool, $bsxWork, $bsxSide, (Join-Path $bsxClaude 'sessions'), (Join-Path $bsxTool 'data\queue'), (Join-Path $bsxTool 'data\open-tabs') -Force

    $bsxId = @{}
    $bsxN = 0
    foreach ($n in 'wait', 'idle', 'tab', 'big', 'cut', 'old1', 'old2') {
        $bsxN++
        $bsxId[$n] = "b5b5b5b5-0000-4000-8000-00000000000$bsxN"
    }
    $bsxReset = [DateTimeOffset]::UtcNow.AddHours(2).ToUnixTimeSeconds()
    $null = New-FakeChat $bsxWork $bsxId.wait 'Scan waiting chat' 1 @('ask me') -HomeDir $bsxClaude
    $null = New-FakeChat $bsxWork $bsxId.idle 'Scan idle chat' 2 @('be idle') -HomeDir $bsxClaude
    $null = New-FakeChat $bsxWork $bsxId.tab 'Scan tab chat' 3 @('come back') -HomeDir $bsxClaude
    $bsxBig = New-FakeChat $bsxWork $bsxId.big 'Scan big chat' 1 @('dig deep') -HomeDir $bsxClaude
    $null = New-FakeChat $bsxWork $bsxId.cut 'Scan cut chat' 1 @('run out') -CutOff -ResetsAt $bsxReset -HomeDir $bsxClaude
    $null = New-FakeChat $bsxWork $bsxId.old1 'Scan first recent' 5 @('one') -HomeDir $bsxClaude
    $null = New-FakeChat $bsxWork $bsxId.old2 'Scan second recent' 6 @('two') -HomeDir $bsxClaude

    # open chats: a process Test-ChatqSessionAlive takes for claude, started here
    $bsxClaudeExe = Join-Path $bsxDir 'claude.exe'
    Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\PING.EXE') -Destination $bsxClaudeExe
    $bsxProcs = @()
    $bsxEnvWas = @{}
    try {
        $bsxNow = [DateTimeOffset]::UtcNow
        foreach ($s in @(@('wait', 'waiting'), @('idle', 'idle'), @('big', 'idle'))) {
            $p = Start-Process -FilePath $bsxClaudeExe -ArgumentList '-n', '600', '127.0.0.1' -WindowStyle Hidden -PassThru
            $bsxProcs += $p
            $e = [ordered]@{ pid = $p.Id; sessionId = $bsxId[$s[0]]; cwd = $bsxWork; status = $s[1]; kind = 'interactive'; entrypoint = 'claude-vscode'
                startedAt = $bsxNow.ToUnixTimeMilliseconds(); updatedAt = $bsxNow.ToUnixTimeMilliseconds() }
            if ($s[1] -eq 'waiting') { $e['waitingFor'] = 'permission' }
            [System.IO.File]::WriteAllText((Join-Path $bsxClaude "sessions\$($p.Id).json"), (ConvertTo-NodeJson $e), $utf8)
        }
        # an agent out, its start past the first 8 MB's reach of the end
        $bsxStart = [ordered]@{ type = 'user'; timestamp = [DateTimeOffset]::UtcNow.AddSeconds(1).UtcDateTime.ToString('o'); sessionId = $bsxId.big
            toolUseResult = [ordered]@{ status = 'async_launched'; agentId = 'a1'; description = 'dig' } }
        $bsxPad = (ConvertTo-NodeJson ([ordered]@{ type = 'progress'; pad = ('x' * 1000) })) + "`n"
        [System.IO.File]::AppendAllText($bsxBig, (ConvertTo-NodeJson $bsxStart) + "`n" + ($bsxPad * 9300), $utf8)
        # a tab with no process, and a window on a folder no chat is in
        # usage as Claude Code caches it, for both sides' words
        $bsxUse = [ordered]@{ cachedUsageUtilization = [ordered]@{ fetchedAtMs = [DateTimeOffset]::UtcNow.AddMinutes(-7).ToUnixTimeMilliseconds()
                utilization = [ordered]@{ limits = @([ordered]@{ kind = 'session'; percent = 40; resets_at = [DateTime]::UtcNow.AddHours(3).ToString('o'); severity = 'normal' }) } } }
        [System.IO.File]::WriteAllText((Join-Path $bsxHome '.claude.json'), (ConvertTo-NodeJson $bsxUse), $utf8)
        $bsxTabs = [ordered]@{ v = 1; pid = $PID; started = [DateTimeOffset]::new((Get-Process -Id $PID).StartTime).ToUnixTimeMilliseconds(); window = 'side'
            tabs = @([ordered]@{ sessionId = $bsxId.tab; cwd = $bsxWork; label = 'Scan tab chat' }); folders = @($bsxSide) }
        [System.IO.File]::WriteAllText((Join-Path $bsxTool "data\open-tabs\$PID.json"), (ConvertTo-NodeJson $bsxTabs), $utf8)
        $bsxJob = [ordered]@{ id = '20261015-100000-0001'; seq = 1; state = 'queued'; kind = 'continue'; provider = 'claude'; title = 'Scan queued job'
            sessionId = $bsxId.old1; cwd = $bsxWork; path = ''; createdAt = [DateTime]::UtcNow.AddMinutes(-5).ToString('o'); attempts = 0; history = @() }
        [System.IO.File]::WriteAllText((Join-Path $bsxTool 'data\queue\20261015-100000-0001.json'), (ConvertTo-NodeJson $bsxJob), $utf8)

        foreach ($n in 'USERPROFILE', 'HOME', 'HOMEDRIVE', 'HOMEPATH', 'APPDATA', 'CLAUDE_CONFIG_DIR', 'CODEX_HOME', 'GEMINI_CLI_HOME', 'COPILOT_HOME') {
            $bsxEnvWas[$n] = [Environment]::GetEnvironmentVariable($n)
        }
        $env:USERPROFILE = $bsxHome
        $env:HOME = $bsxHome
        $env:HOMEDRIVE = Split-Path -Qualifier $bsxHome
        $env:HOMEPATH = Split-Path -NoQualifier $bsxHome
        $env:APPDATA = Join-Path $bsxHome 'appdata'
        # unset: ~/.claude, with its .claude.json beside it, for both sides
        $env:CLAUDE_CONFIG_DIR = $null
        $env:CODEX_HOME = Join-Path $bsxHome '.codex'
        $env:GEMINI_CLI_HOME = $bsxHome
        $env:COPILOT_HOME = Join-Path $bsxHome '.copilot'

        $bsxScript = @'
param($Tool, $Exe, $Out, $Answer)
$ErrorActionPreference = 'Stop'
$data = Join-Path $Tool 'data'
# a folder by its name alone: NTFS brings its write time up to date late, so
# one can move here with nothing written since the files above
function Get-Listing { @(Get-ChildItem -LiteralPath $data -Recurse -Force | ForEach-Object { if ($_.PSIsContainer) { $_.FullName } else { "$($_.FullName)|$($_.Length)|$($_.LastWriteTimeUtc.Ticks)" } }) -join "`n" }
$before = Get-Listing
$a = @('--board-scan', '--format', '1', '--data', $data, '--claude-home', (Join-Path $env:USERPROFILE '.claude'), '--codex-home', $env:CODEX_HOME,
    '--gemini-home', (Join-Path $env:USERPROFILE '.gemini'), '--copilot-home', $env:COPILOT_HOME, '--out', $Out)
$clock = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process -FilePath $Exe -ArgumentList (($a | ForEach-Object { "`"$_`"" }) -join ' ') -PassThru -Wait -WindowStyle Hidden
$ms = $clock.ElapsedMilliseconds
$after = Get-Listing
$same = $after -ceq $before
$moved = @(Compare-Object @($before -split "`n") @($after -split "`n") | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" }) -join '; '
$res = [ordered]@{ code = $p.ExitCode; ms = $ms; same = $same; moved = $moved }
[System.IO.File]::WriteAllText($Answer, (ConvertTo-Json $res -Depth 4))
'@
        $bsxFile = Join-Path $bsxDir 'scan.ps1'
        [System.IO.File]::WriteAllText($bsxFile, $bsxScript, [System.Text.UTF8Encoding]::new($true))
        $bsxAnswer = Join-Path $bsxDir 'answer.json'
        $bsxSaid = @(& (Get-Process -Id $PID).Path -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $bsxFile $bsxTool $suiteOverlay (Join-Path $bsxDir 'board-scan.json') $bsxAnswer 2>&1 | ForEach-Object { "$_" })
        $bsxGot = if (Test-Path -LiteralPath $bsxAnswer) { [System.IO.File]::ReadAllText($bsxAnswer) | ConvertFrom-Json }
    }
    finally {
        foreach ($n in @($bsxEnvWas.Keys)) { [Environment]::SetEnvironmentVariable($n, $bsxEnvWas[$n]) }
        foreach ($p in $bsxProcs) { if (-not $p.HasExited) { $p.Kill() } }
    }
    Check 'the exe writes its scan and nothing in the data folder' ($bsxGot -and $bsxGot.code -eq 0 -and $bsxGot.same) "exit $($bsxGot.code), data same $($bsxGot.same) $($bsxGot.moved): $($bsxSaid -join ' | ')"
    if ($bsxGot) { Write-Host "  [exe] --board-scan $($bsxGot.ms) ms" -ForegroundColor DarkGray }
}
