# tests/sections/runs.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# --- runs, round 1: the two forwarders (chatrun, chatruns) --------------------
Section 'runs: chatrun and chatruns'
# A smoke test of the forwarders and nothing more: the rules, the states and
# every printed line are chatqd run's, proved by cargo test
# (native/crates/chatqd/tests/runs.rs). Here: what chatrun and chatruns hand
# to chatqd, how they find it, that they wait for it and keep its exit code,
# and the text that only Windows PowerShell 5.1 mangles. Two halves. The
# first runs a stand-in chatqd (a tiny exe built here with the .NET csc.exe
# that every Windows has) that writes down what it was given. The second
# needs a release build of native/Cargo.toml's version at
# native\target\release\chatqd.exe (or native\target\x86_64-pc-windows-msvc\release,
# Get-RealChatqd), as native.ps1's real-chatqd checks do,
# and is skipped, said in yellow, without it. Every run is started in a root
# under the sandbox, and every process it leaves is ended at the end.

$rnT = 'x86_64-pc-windows-msvc'
$rnBase = Join-Path $sb 'runs'
$null = New-Item -ItemType Directory -Path $rnBase -Force
$rnPs51 = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$rnPwsh = Get-Command pwsh -CommandType Application -EA SilentlyContinue | Select-Object -First 1 -ExpandProperty Source
$rnVars = 'START', 'NAME', 'CWD', 'STOP', 'WAIT', 'GO', 'REFUSE', 'ALL', 'JSON'
$rnHard = 'cmd /u /c echo say "two words" ' + (U '\ud55c\uae00') + ' C:\back\'
$rnHardLog = 'say "two words" ' + (U '\ud55c\uae00') + ' C:\back\'

function Get-RnLeft { @($rnVars | Where-Object { [Environment]::GetEnvironmentVariable("CHATQ_RUN_$_") }) }
function Read-RnRec {
    # what the stand-in saw in the last call: the file's last record, as name -> value
    $rnHt = @{}
    if (-not (Test-Path -LiteralPath $env:FAKE_RUN_REC)) { return $rnHt }
    foreach ($rnL in ([IO.File]::ReadAllText($env:FAKE_RUN_REC, $utf8) -split "\r?\n")) {
        if ($rnL -eq '--') { continue }
        if ($rnL -match '^(\w+)=(.*)$') { $rnHt[$Matches[1]] = $Matches[2] }
    }
    $rnHt
}
function Reset-RnRec { Remove-Item -LiteralPath $env:FAKE_RUN_REC -Force -EA SilentlyContinue }
function Wait-Rn([scriptblock]$What, [int]$Secs = 30) {
    $until = (Get-Date).AddSeconds($Secs)
    while (-not (& $What)) { if ((Get-Date) -gt $until) { return $false }; Start-Sleep -Milliseconds 150 }
    return $true
}
function New-RnRoot([string]$Name, [switch]$Exe) {
    # a root with a copy of the tool (a child dot-sources its loader) and its own data/;
    # -Exe also puts the release chatqd where the stable copy goes
    $rnD = Join-Path $rnBase $Name
    $null = New-Item -ItemType Directory -Path (Join-Path $rnD 'data') -Force
    Copy-Item -LiteralPath (Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1') -Destination $rnD -Force
    Copy-Item -LiteralPath (Join-Path $sb 'tool\src') -Destination $rnD -Recurse -Force
    [IO.File]::WriteAllText((Join-Path $rnD 'data\config.json'), '{"overlay":{"autoStart":false}}', $utf8)
    if ($Exe) {
        $rnB = Join-Path $rnD "bin\current\$rnT"
        $null = New-Item -ItemType Directory -Path $rnB -Force
        Copy-Item -LiteralPath $rnExe -Destination (Join-Path $rnB 'chatqd.exe')
    }
    $rnD
}
function Invoke-RnChild([string]$Ps, [string]$Dir, [string]$Body) {
    # a process of $Ps that loads $Dir's tool and runs $Body, as a Bash call's
    # shell does; what it printed, and its exit code
    $rnF = Join-Path $Dir ('child-' + [guid]::NewGuid().ToString('N').Substring(0, 8) + '.ps1')
    [IO.File]::WriteAllText($rnF, "`$ErrorActionPreference = 'Continue'`r`n. '$(Join-Path $Dir 'Chat-Session-Agent-Mk5.ps1')'`r`nSet-StrictMode -Off`r`n$Body`r`n", [System.Text.UTF8Encoding]::new($true))
    $rnEap = $ErrorActionPreference
    try {
        $ErrorActionPreference = 'Continue'
        $rnO = @(& $Ps -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $rnF 2>&1 | ForEach-Object { "$_" })
        [pscustomobject]@{ Code = $LASTEXITCODE; Out = $rnO }
    }
    finally { $ErrorActionPreference = $rnEap }
}
function Get-RnLine($R, [string]$Key) {
    $rnL = @($R.Out | Where-Object { $_ -like "RN`t$Key`t*" })[0]
    if ($rnL) { $rnL.Split("`t")[2] }
}
function Get-RnRun([string]$Dir, [string]$Name) {
    # a run's record by its name, read from data/runs as chatqd writes it
    foreach ($rnF in @(Get-ChildItem -LiteralPath (Join-Path $Dir 'data\runs') -Filter '*.json' -EA SilentlyContinue)) {
        try { $rnR = [IO.File]::ReadAllText($rnF.FullName, $utf8) | ConvertFrom-Json } catch { continue }
        if ($rnR.name -ceq $Name) { return $rnR }
    }
}

# --- the docs the runs section is asked to hold --------------------------------
$rnReadme = [IO.File]::ReadAllText((Join-Path $root 'README.md'), $utf8)
$rnChangelog = [IO.File]::ReadAllText((Join-Path $root 'CHANGELOG.md'), $utf8)
$rnTesting = [IO.File]::ReadAllText((Join-Path $root 'TESTING.md'), $utf8)
$rnByHand = [IO.File]::ReadAllText((Join-Path $root 'docs\testing-by-hand.md'), $utf8)
# the runs' area of TESTING.md: from its heading to the next one
$rnArea = [regex]::Match($rnTesting, '(?ms)^### Runs and job options\r?$.*?(?=^##)').Value
Check 'the README names chatrun, chatruns and chatqd run wait' (
    $rnReadme.Contains('`chatrun ') -and $rnReadme.Contains('`chatruns') -and $rnReadme.Contains('chatqd.exe run wait')) ''
Check 'the CHANGELOG has the runs entry, TESTING''s "Runs and job options" table names this section, and testing-by-hand.md has the runs heading there' (
    $rnChangelog -match '(?m)^## \d+\.\d+\.\d+ \u2014 Runs: long commands that outlive the chat\r?$' -and
    $rnArea -match '(?m)^\|.*\(tests/sections/runs\.ps1\)' -and
    $rnByHand -match '(?ms)^## Runs and job options\r?$(?:(?!^## ).)*?^### Runs survive the session\r?$') ''

# --- registration: help, the lazy shell's list, the cheat sheet ---------------
Check 'chatrun and chatruns have help, a stand-in in a lazy shell, and a line in the cheat sheet' (
    (Get-Help chatrun).Synopsis -like 'Run a long command in the background*not chatqrun*' -and (Get-Help chatruns).Synopsis -like 'The runs chatrun started*' -and
    'chatrun' -in $script:ChatShellCommands -and 'chatruns' -in $script:ChatShellCommands -and
    (chat *>&1 | Out-String -Width 400).Contains('chatrun "cmd" [-Name n]')) ''

if (-not $script:ChatqIsWindows) { Write-Host '  skip  runs: Windows only for now' -ForegroundColor Yellow; return }

# --- the stand-in chatqd ------------------------------------------------------
# A winexe, as chatqd is GUI-subsystem. It writes the CHATQ_RUN_* it was given
# and its own arguments and path to FAKE_RUN_REC, says FAKE_RUN_SAY (or, for
# `run complete`, FAKE_RUN_COMPLETE) in UTF-8, and exits FAKE_RUN_EXIT.
$rnCsc = Join-Path $env:windir 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$rnFake = Join-Path $rnBase 'fake\chatqd.exe'
$rnBuilt = $false
if (Test-Path -LiteralPath $rnCsc) {
    $null = New-Item -ItemType Directory -Path (Split-Path $rnFake -Parent) -Force
    $rnSrc = Join-Path $rnBase 'fake\fake.cs'
    [IO.File]::WriteAllText($rnSrc, @'
using System;
using System.IO;
using System.Text;
static class Fake {
    static int Main(string[] a) {
        var utf8 = new UTF8Encoding(false);
        var rec = Environment.GetEnvironmentVariable("FAKE_RUN_REC");
        if (!string.IsNullOrEmpty(rec)) {
            var sb = new StringBuilder();
            sb.AppendLine("exe=" + System.Reflection.Assembly.GetExecutingAssembly().Location);
            sb.AppendLine("args=" + string.Join("|", a));
            foreach (var n in new[] { "START", "NAME", "CWD", "STOP", "WAIT", "GO", "REFUSE", "ALL", "JSON" }) {
                var v = Environment.GetEnvironmentVariable("CHATQ_RUN_" + n);
                if (!string.IsNullOrEmpty(v)) sb.AppendLine(n + "=" + v);
            }
            File.AppendAllText(rec, sb.ToString() + "--\r\n", utf8);
        }
        var say = Environment.GetEnvironmentVariable(a.Length > 1 && a[1] == "complete" ? "FAKE_RUN_COMPLETE" : "FAKE_RUN_SAY") ?? "";
        var bytes = utf8.GetBytes(say);
        using (var o = Console.OpenStandardOutput()) o.Write(bytes, 0, bytes.Length);
        int code;
        int.TryParse(Environment.GetEnvironmentVariable("FAKE_RUN_EXIT"), out code);
        return code;
    }
}
'@, $utf8)
    $null = & $rnCsc /nologo /target:winexe "/out:$rnFake" $rnSrc 2>&1
    $rnBuilt = Test-Path -LiteralPath $rnFake
}
if (-not $rnBuilt) { Write-Host "  skip  runs: no csc.exe at $rnCsc to build the stand-in chatqd" -ForegroundColor Yellow }
else {
    $rnWas = @{ Root = $script:ChatRoot; Chatqd = $env:CHATQ_CHATQD; Enc = [Console]::OutputEncoding }
    $env:FAKE_RUN_REC = Join-Path $rnBase 'fake\rec.txt'
    $rnFb = New-RnRoot 'fb'
    try {
        # --- what chatrun hands over: one variable each, exactly one subcommand's ---
        $env:CHATQ_CHATQD = $rnFake
        $script:ChatRoot = $rnFb
        $env:FAKE_RUN_EXIT = '0'
        Reset-RnRec
        chatrun $rnHard -Name 'nm one' -Cwd 'C:\work dir\'
        $rnA = Read-RnRec
        $rnALeft = @(Get-RnLeft)
        Check 'chatrun hands its command, name and cwd to chatqd in CHATQ_RUN_START, _NAME and _CWD, unchanged, with no subcommand word' (
            $rnA['START'] -ceq $rnHard -and $rnA['NAME'] -ceq 'nm one' -and $rnA['CWD'] -ceq 'C:\work dir\' -and $rnA['args'] -ceq "run|--root|$rnFb" -and
            ($rnA.Keys | Where-Object { $_ -in $rnVars } | Sort-Object) -join ',' -eq 'CWD,NAME,START') (($rnA.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join '; ')
        Check 'and takes its variables off again: none is left in the shell' ($rnALeft.Count -eq 0) ($rnALeft -join ',')
        Reset-RnRec
        chatrun 'echo hi'
        $rnA = Read-RnRec
        Check 'without -Cwd the run is in this shell''s folder, which is not always the process''s' ($rnA['CWD'] -ceq (Get-Location).ProviderPath) "$($rnA['CWD']) / $((Get-Location).ProviderPath)"
        $rnBad = @()
        foreach ($rnK in 'Stop', 'Wait', 'Go', 'Refuse') {
            Reset-RnRec
            $rnP = @{ $rnK = '7' }
            chatrun @rnP
            $rnA = Read-RnRec
            $rnSetNames = @($rnA.Keys | Where-Object { $_ -in 'START', 'STOP', 'WAIT', 'GO', 'REFUSE' } | Sort-Object)
            if (($rnSetNames -join ',') -ne $rnK.ToUpper() -or $rnA[$rnK.ToUpper()] -cne '7' -or $rnA['args'] -cne "run|--root|$rnFb") { $rnBad += "$rnK -> $($rnSetNames -join ',')" }
        }
        Check 'chatrun -Stop, -Wait, -Go and -Refuse each reach chatqd as the one subcommand variable of their name, and no other' (-not $rnBad -and @(Get-RnLeft).Count -eq 0) ($rnBad -join '; ')
        Reset-RnRec
        chatruns
        $rnA = Read-RnRec
        $rnB1 = "$($rnA['args']) $($rnA['ALL']) $($rnA['JSON'])"
        Reset-RnRec
        chatruns -All -Json
        $rnA = Read-RnRec
        Check 'chatruns hands over `list` and its two switches as CHATQ_RUN_ALL and _JSON, and takes them off again' (
            $rnB1 -ceq "run|list|--root|$rnFb False False" -and "$($rnA['ALL']) $($rnA['JSON'])" -ceq 'True True' -and @(Get-RnLeft).Count -eq 0) "$rnB1 / $($rnA['ALL']) $($rnA['JSON'])"

        # --- the exit code is chatqd's, and the shell goes on ---
        $env:FAKE_RUN_EXIT = '3'
        chatrun -Wait x
        $rnC3 = $LASTEXITCODE
        $env:FAKE_RUN_EXIT = '0'
        chatrun -Wait x
        Check 'chatrun leaves $LASTEXITCODE as chatqd exited, and does not end the shell' ($rnC3 -eq 3 -and $LASTEXITCODE -eq 0) "$rnC3 / $LASTEXITCODE"

        # --- a throwing call: variables off, the console's encoding put back ---
        $rnBroken = Join-Path $rnBase 'broken\chatqd.exe'
        $null = New-Item -ItemType Directory -Path (Split-Path $rnBroken -Parent) -Force
        [IO.File]::WriteAllText($rnBroken, 'not an exe', $utf8)
        $env:CHATQ_CHATQD = $rnBroken
        $rnCp = $null
        try { [Console]::OutputEncoding = [Text.Encoding]::GetEncoding(437); $rnCp = 437 } catch { $rnCp = [Console]::OutputEncoding.CodePage }
        $rnThrew = try { chatrun -Go 5; $false } catch { $true }
        $rnLeft = @(Get-RnLeft)
        $rnCpAfter = [Console]::OutputEncoding.CodePage
        [Console]::OutputEncoding = $rnWas.Enc
        Check 'a chatrun that throws leaves no variable behind and the console''s output encoding as it was' (
            $rnThrew -and $rnLeft.Count -eq 0 -and $rnCpAfter -eq $rnCp) "threw $rnThrew; left $($rnLeft -join ','); $rnCp -> $rnCpAfter"
        # and a normal one
        $env:CHATQ_CHATQD = $rnFake
        try { [Console]::OutputEncoding = [Text.Encoding]::GetEncoding(437); $rnCp = 437 } catch { $rnCp = [Console]::OutputEncoding.CodePage }
        chatrun -Go 5
        $rnCpAfter = [Console]::OutputEncoding.CodePage
        [Console]::OutputEncoding = $rnWas.Enc
        Check 'and a normal one puts it back too' ($rnCpAfter -eq $rnCp) "$rnCp -> $rnCpAfter"

        # --- where chatqd is looked for: the stable copy, bin/<version>, CHATQ_CHATQD ---
        $rnFb2 = Join-Path $rnBase 'fb2'
        $rnStable = Join-Path $rnFb2 "bin\current\$rnT\chatqd.exe"
        $rnVerExe = Join-Path $rnFb2 "bin\$($script:ChatVersion)\$rnT\chatqd.exe"
        foreach ($rnF in $rnStable, $rnVerExe) {
            $null = New-Item -ItemType Directory -Path (Split-Path $rnF -Parent) -Force
            Copy-Item -LiteralPath $rnFake -Destination $rnF -Force
        }
        Remove-Item env:CHATQ_CHATQD -EA SilentlyContinue
        $script:ChatRoot = $rnFb2
        Reset-RnRec; chatrun -Stop 1; $rnE1 = (Read-RnRec)['exe']
        Remove-Item -LiteralPath $rnStable -Force
        Reset-RnRec; chatrun -Stop 1; $rnE2 = (Read-RnRec)['exe']
        Remove-Item -LiteralPath $rnVerExe -Force
        $env:CHATQ_CHATQD = $rnFake
        Reset-RnRec; chatrun -Stop 1; $rnE3 = (Read-RnRec)['exe']
        Check 'chatqd is the stable copy first, else bin/<version>, else CHATQ_CHATQD' (
            $rnE1 -ieq $rnStable -and $rnE2 -ieq $rnVerExe -and $rnE3 -ieq $rnFake) "$rnE1 / $rnE2 / $rnE3"
        Remove-Item env:CHATQ_CHATQD -EA SilentlyContinue
        $rnS1 = @(chatrun 'x' 6>&1 | ForEach-Object { "$_" })
        $rnX1 = $LASTEXITCODE
        $rnS2 = @(chatruns 6>&1 | ForEach-Object { "$_" })
        $rnX2 = $LASTEXITCODE
        $global:LASTEXITCODE = 0
        $rnS3 = @(Invoke-ChatRunNative -Capture -ArgList 'complete', 'x' 6>&1)
        Check 'with no chatqd anywhere: one literal line and exit 1, and nothing at all for a tab completion' (
            $rnS1.Count -eq 1 -and $rnS1[0] -ceq '  runs need chatqd: native\stage.ps1' -and $rnX1 -eq 1 -and $rnS2.Count -eq 1 -and $rnS2[0] -ceq $rnS1[0] -and $rnX2 -eq 1 -and
            $rnS3.Count -eq 0 -and $LASTEXITCODE -eq 1) "$($rnS1 -join '|') $rnX1 / $($rnS2 -join '|') $rnX2 / $($rnS3 -join '|')"

        # --- the completer ---
        $env:CHATQ_CHATQD = $rnFake
        $script:ChatRoot = $rnFb
        $env:FAKE_RUN_COMPLETE = "20261206-101500-a3f1`r`n20261206-111500-b2c4`r`n"
        Reset-RnRec
        $rnM = @((TabExpansion2 -inputScript 'chatrun -Stop 2026' -cursorColumn 18).CompletionMatches | ForEach-Object { $_.CompletionText })
        $rnM2 = @((TabExpansion2 -inputScript 'chatrun -Go ' -cursorColumn 12).CompletionMatches | ForEach-Object { $_.CompletionText })
        Check 'chatrun -Stop <Tab> and -Go <Tab> offer the lines chatqd run complete printed, asked with the word typed' (
            ($rnM -join ',') -ceq '20261206-101500-a3f1,20261206-111500-b2c4' -and (($rnM2 -join ',') -ceq ($rnM -join ',')) -and
            (Read-RnRec)['args'] -like 'run|complete|*') "$($rnM -join ',') / $($rnM2 -join ',') / $((Read-RnRec)['args'])"
        Remove-Item env:FAKE_RUN_COMPLETE -EA SilentlyContinue

        # --- a pipe, in each shell: chatruns -Json unchanged, and Korean text through the capture ---
        $env:FAKE_RUN_SAY = '[{"id":"x","name":"' + (U '\ud55c\uae00') + '"}]'
        $rnBad = @()
        foreach ($rnShell in @($rnPs51, $rnPwsh) | Where-Object { $_ }) {
            $rnOut = Join-Path $rnFb 'captured.txt'
            Remove-Item -LiteralPath $rnOut -Force -EA SilentlyContinue
            $rnR = Invoke-RnChild $rnShell $rnFb "chatruns -Json`r`n`$t = Invoke-ChatRunNative -Capture -ArgList 'list'`r`n[IO.File]::WriteAllText('$rnOut', `$t, [Text.UTF8Encoding]::new(`$false))"
            $rnGot = if (Test-Path -LiteralPath $rnOut) { [IO.File]::ReadAllText($rnOut, $utf8).TrimEnd() } else { '<none>' }
            if ($rnGot -cne $env:FAKE_RUN_SAY) { $rnBad += "$(Split-Path $rnShell -Leaf) captured '$rnGot'" }
            if (@($rnR.Out | Where-Object { $_ -like '[[]{"id":"x","name":"*"}]' }).Count -ne 1) { $rnBad += "$(Split-Path $rnShell -Leaf) printed '$($rnR.Out -join '|')'" }
        }
        Check 'chatruns -Json prints what chatqd printed, and the capture decodes its UTF-8 Korean, in Windows PowerShell 5.1 and in pwsh 7 where it is' (-not $rnBad) ($rnBad -join '; ')
    }
    finally {
        $script:ChatRoot = $rnWas.Root
        if ($null -ne $rnWas.Chatqd) { $env:CHATQ_CHATQD = $rnWas.Chatqd } else { Remove-Item env:CHATQ_CHATQD -EA SilentlyContinue }
        try { [Console]::OutputEncoding = $rnWas.Enc } catch {}
        foreach ($rnN in 'FAKE_RUN_REC', 'FAKE_RUN_SAY', 'FAKE_RUN_COMPLETE', 'FAKE_RUN_EXIT') { Remove-Item "env:$rnN" -EA SilentlyContinue }
        foreach ($rnN in $rnVars) { Remove-Item "env:CHATQ_RUN_$rnN" -EA SilentlyContinue }
    }
}

# --- the real chatqd ----------------------------------------------------------
$rnExe = Get-RealChatqd
$rnVer = if (Test-Path -LiteralPath (Join-Path $root 'native\Cargo.toml')) { [regex]::Match([IO.File]::ReadAllText((Join-Path $root 'native\Cargo.toml')), '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value }
$rnAnswer = $null
if (Test-Path -LiteralPath $rnExe) {
    $rnReal = New-RnRoot 'real' -Exe
    $rnAnswer = (& $rnExe version --root $rnReal | Out-String).Trim()
}
if (-not (Test-Path -LiteralPath $rnExe) -or -not $rnVer) {
    Write-Host "  skip  runs, the real chatqd: no build at native\target\release or native\target\x86_64-pc-windows-msvc\release" -ForegroundColor Yellow
}
elseif ($rnAnswer -cne "chatqd $rnVer $rnT") {
    Write-Host "  skip  runs, the real chatqd: the build at $rnExe says '$rnAnswer', native/Cargo.toml and the scripts $rnVer - build it again (TESTING.md, S55)" -ForegroundColor Yellow
}
else {
    $rnRealExe = Join-Path $rnReal "bin\current\$rnT\chatqd.exe"
    $rnLoader = Join-Path $rnReal 'Chat-Session-Agent-Mk5.ps1'
    $rnStRoot = New-RnRoot 'stage' -Exe
    $rnWas2 = @{ Chatqd = $env:CHATQ_CHATQD; Claude = $env:CLAUDECODE; Watcher = $env:CHATQ_WATCHER; All = $env:CHATQ_ALLPARTS }
    Remove-Item env:CHATQ_CHATQD -EA SilentlyContinue
    function Get-RnId($Text) { $rnM = [regex]::Match(($Text -join "`n"), 'run #\d+ (\d{8}-\d{6}-[0-9a-f]{4})'); if ($rnM.Success) { $rnM.Groups[1].Value } }
    function Stop-RnAll {
        # every command a run here left, and every chatqd that runs from under the sandbox's runs/
        $rnEap = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            foreach ($rnF in @(Get-ChildItem -LiteralPath $rnBase -Recurse -Filter '*.json' -File -EA SilentlyContinue | Where-Object { $_.DirectoryName -like '*\data\runs' })) {
                $rnR = try { [IO.File]::ReadAllText($rnF.FullName, $utf8) | ConvertFrom-Json } catch { $null }
                # only the process the record's own start time names: a pid is reused
                $rnPr = if ($rnR -and $rnR.pid) { Get-Process -Id ([int]$rnR.pid) -EA SilentlyContinue }
                $rnSame = try { $rnPr -and [math]::Abs(($rnPr.StartTime.ToUniversalTime() - [DateTime]::FromFileTimeUtc([long]$rnR.pidStart)).TotalSeconds) -lt 30 } catch { $false }
                if ($rnSame) { $null = & taskkill.exe /PID $rnR.pid /T /F 2>&1 }
            }
            foreach ($rnP in @(Get-CimInstance Win32_Process -Filter "Name like 'chatqd%.exe'" -EA SilentlyContinue | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($rnBase, [StringComparison]::OrdinalIgnoreCase) })) {
                Stop-Process -Id $rnP.ProcessId -Force -EA SilentlyContinue
            }
        }
        finally { $ErrorActionPreference = $rnEap }
    }
    try {
        # --- a run through chatrun, and what chatqd says of it ---
        $rnR = Invoke-RnChild $rnPs51 $rnReal @'
chatrun 'cmd /c "exit 3"' -Name three -Cwd $env:SystemRoot
"RN`tstart`t$LASTEXITCODE"
chatrun -Wait three
"RN`twait`t$LASTEXITCODE"
chatruns -All
"RN`tlist`t$LASTEXITCODE"
exit 77
'@
        $rnId = Get-RnId $rnR.Out
        $rnJ = if ($rnId) { @(& $rnRealExe run list --all --json --root $rnReal | Out-String | ConvertFrom-Json | Where-Object { $_.id -eq $rnId })[0] }
        $rnRec = Get-RnRun $rnReal 'three'
        Check 'chatrun starts a run: its command, name and cwd arrive, chatqd''s answer is printed, -Wait leaves $LASTEXITCODE at the run''s own 3, and chatruns lists it' (
            $rnId -and $rnJ.name -ceq 'three' -and $rnJ.command -ceq 'cmd /c "exit 3"' -and $rnJ.cwd -ieq $env:SystemRoot -and $rnJ.state -eq 'failed' -and $rnJ.exit -eq 3 -and
            $rnRec.id -eq $rnId -and $rnRec.by -eq 'cli' -and
            (Get-RnLine $rnR 'start') -eq '0' -and (Get-RnLine $rnR 'wait') -eq '3' -and (Get-RnLine $rnR 'list') -eq '0' -and $rnR.Code -eq 77 -and
            @($rnR.Out | Where-Object { $_ -match "^  #\d+ three  failed  exit 3" }).Count -eq 1 -and
            @($rnR.Out | Where-Object { $_ -match "^  #-\s+failed\s+\S+\s+three\s+exit 3" }).Count -eq 1) (($rnR.Out -join ' | ') + " / $($rnJ | ConvertTo-Json -Compress)")

        # --- the hard text, as Windows PowerShell 5.1 mangles it, through the real chatrun ---
        $rnBad = @()
        foreach ($rnShell in @($rnPs51, $rnPwsh) | Where-Object { $_ }) {
            $rnTag = 'hard-' + [IO.Path]::GetFileNameWithoutExtension($rnShell)
            $rnR = Invoke-RnChild $rnShell $rnReal ('$hard = ''cmd /u /c echo say "two words" '' + [regex]::Unescape(''\ud55c\uae00'') + '' C:\back\''' + "`r`nchatrun `$hard -Name $rnTag`r`nchatrun -Wait $rnTag`r`n`"RN``twait``t`$LASTEXITCODE`"`r`n")
            $rnRec = Get-RnRun $rnReal $rnTag
            $rnLogFile = if ($rnRec) { Join-Path $rnReal "data\runs\$($rnRec.id).log" }
            $rnLogText = if ($rnLogFile -and (Test-Path -LiteralPath $rnLogFile)) { [Text.Encoding]::Unicode.GetString([IO.File]::ReadAllBytes($rnLogFile)).TrimEnd("`r", "`n") }
            if (-not $rnRec -or $rnRec.command -cne $rnHard -or $rnLogText -cne $rnHardLog -or (Get-RnLine $rnR 'wait') -ne '0') { $rnBad += "$rnTag recorded '$($rnRec.command)', the child said '$rnLogText', wait $(Get-RnLine $rnR 'wait')" }
        }
        Check 'embedded double quotes, Korean text and a trailing backslash reach the command unchanged through chatrun, in Windows PowerShell 5.1 and in pwsh 7 where it is' (-not $rnBad) ($rnBad -join '; ')

        # --- chatrun returns before its command ends; -Stop ends it; -Wait says 130 ---
        $rnR = Invoke-RnChild $rnPs51 $rnReal "chatrun 'ping -n 40 127.0.0.1 >nul' -Name long`r`n`"RN``tstart``t`$LASTEXITCODE`""
        $rnRec = Get-RnRun $rnReal 'long'
        $rnOk = $rnRec -and $rnRec.state -eq 'running' -and (Get-Process -Id ([int]$rnRec.pid) -EA SilentlyContinue)
        $rnR2 = Invoke-RnChild $rnPs51 $rnReal "chatrun -Stop long`r`n`"RN``tstop``t`$LASTEXITCODE`"`r`nchatrun -Wait long`r`n`"RN``twait``t`$LASTEXITCODE`""
        $rnGone = Wait-Rn { -not (Get-Process -Id ([int]$rnRec.pid) -EA SilentlyContinue) }
        $rnRec2 = Get-RnRun $rnReal 'long'
        Check 'chatrun returns while its command still runs (the pipe is not held by the supervisor), -Stop ends it and its processes, and -Wait says 130' (
            $rnOk -and (Get-RnLine $rnR 'start') -eq '0' -and (Get-RnLine $rnR2 'stop') -eq '0' -and (Get-RnLine $rnR2 'wait') -eq '130' -and $rnGone -and $rnRec2.state -eq 'stopped') (
            "state $($rnRec.state); " + ($rnR.Out -join ' | ') + ' // ' + ($rnR2.Out -join ' | ') + "; ended $($rnRec2.state)")

        # --- a supervisor killed, then its command: unwatched, then lost, and -Wait says 255 ---
        $rnR = Invoke-RnChild $rnPs51 $rnReal "chatrun 'ping -n 60 127.0.0.1 >nul' -Name lost"
        $rnRec = Get-RnRun $rnReal 'lost'
        $rnHeld = if ($rnRec) { (Get-CimInstance Win32_Process -Filter "ProcessId=$([int]$rnRec.pid)" -EA SilentlyContinue).ParentProcessId }
        $rnHeldExe = if ($rnHeld) { (Get-CimInstance Win32_Process -Filter "ProcessId=$([int]$rnHeld)" -EA SilentlyContinue).ExecutablePath }
        $rnUnw = $false
        if ($rnHeldExe -and $rnHeldExe -ieq $rnRealExe) {
            Stop-Process -Id $rnHeld -Force
            $rnUnw = Wait-Rn { $rnXx = @(& $rnRealExe run list --json --root $rnReal | Out-String | ConvertFrom-Json | Where-Object { $_.name -ceq 'lost' })[0]; $rnXx -and $rnXx.state -eq 'running' -and $rnXx.unwatched }
            $null = & taskkill.exe /PID $rnRec.pid /T /F 2>&1
        }
        $rnR2 = Invoke-RnChild $rnPs51 $rnReal "chatrun -Wait lost`r`n`"RN``twait``t`$LASTEXITCODE`""
        Check 'a run whose supervisor was killed reads running and unwatched, and once its command ends chatrun -Wait leaves $LASTEXITCODE at 255' (
            $rnUnw -and (Get-RnLine $rnR2 'wait') -eq '255' -and @($rnR2.Out | Where-Object { $_ -like '*exit code unknown*' }).Count -ge 1) "held '$rnHeldExe'; unwatched $rnUnw; $($rnR2.Out -join ' | ')"

        # --- the documented background form: a Bash call's shell loads the loader and waits ---
        $rnO = & $rnRealExe run start 'cmd /c exit 3' --name bash --root $rnReal | Out-String
        $rnBid = Get-RnId $rnO
        $env:CLAUDECODE = '1'
        Remove-Item env:CHATQ_WATCHER, env:CHATQ_ALLPARTS -EA SilentlyContinue
        try {
            $rnEap = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
            $rnBo = @(& $rnPs51 -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command ". '$rnLoader'; chatrun -Wait $rnBid; exit `$LASTEXITCODE" 2>&1 | ForEach-Object { "$_" })
            $rnBc = $LASTEXITCODE
            $ErrorActionPreference = $rnEap
        }
        finally {
            if ($null -ne $rnWas2.Claude) { $env:CLAUDECODE = $rnWas2.Claude } else { Remove-Item env:CLAUDECODE -EA SilentlyContinue }
            if ($null -ne $rnWas2.Watcher) { $env:CHATQ_WATCHER = $rnWas2.Watcher }
            if ($null -ne $rnWas2.All) { $env:CHATQ_ALLPARTS = $rnWas2.All }
        }
        Check 'dot-sourcing the loader as a Bash call does and running chatrun -Wait <id> exits with the run''s code, and starts no watcher' (
            $rnBid -and $rnBc -eq 3 -and -not (Test-Path -LiteralPath (Join-Path $rnReal 'data\watcher.pid')) -and -not (Test-Path -LiteralPath (Join-Path $rnReal 'data\watcher.lock'))) "exit $rnBc; $($rnBo -join ' | ')"
    }
    finally {
        Stop-RnAll
        if ($null -ne $rnWas2.Chatqd) { $env:CHATQ_CHATQD = $rnWas2.Chatqd }
    }

    # --- native\stage.ps1 with a supervisor alive (the existing script, new case) ---
    # A run's supervisor is the exe it was started from. From the stable copy: the
    # copy is renamed aside and the new build put in its place. From bin/<v>: the
    # script says so, and copies nothing.
    try {
        $rnStT = Join-Path $rnBase 'st-target'
        $rnStB = [IO.Path]::Combine($rnStT, $rnT, 'release', 'chatqd.exe')
        $null = New-Item -ItemType Directory -Path (Split-Path $rnStB -Parent) -Force
        $rnStStable = Join-Path $rnStRoot "bin\current\$rnT\chatqd.exe"
        $rnStVer = Join-Path $rnStRoot "bin\$rnVer\$rnT\chatqd.exe"
        $null = New-Item -ItemType Directory -Path (Split-Path $rnStVer -Parent) -Force
        Copy-Item -LiteralPath $rnExe -Destination $rnStVer
        $rnStLen = (Get-Item -LiteralPath $rnExe).Length
        $rnStBuild = {
            param([int]$Extra)
            Copy-Item -LiteralPath $rnExe -Destination $rnStB -Force
            $rnFs = [IO.File]::Open($rnStB, 'Append', 'Write')
            try { $rnFs.Write([byte[]]::new($Extra), 0, $Extra) } finally { $rnFs.Dispose() }
        }
        $rnStRun = {
            $rnEap = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
            try {
                $rnO = @(& $rnPs51 -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $root 'native\stage.ps1') -NoBuild -NoOverlay -Root $rnStRoot -TargetDir $rnStT 2>&1 | ForEach-Object { "$_" })
                [pscustomobject]@{ Code = $LASTEXITCODE; Out = $rnO -join ' | ' }
            }
            finally { $ErrorActionPreference = $rnEap }
        }
        # 1: held by the stable copy
        $rnO1 = & $rnStStable run start 'ping -n 60 127.0.0.1 >nul' --name stA --root $rnStRoot | Out-String
        $rnH1 = @(Get-CimInstance Win32_Process -Filter "Name='chatqd.exe'" | Where-Object { $_.ExecutablePath -ieq $rnStStable }).Count
        & $rnStBuild 1
        $rnS1 = & $rnStRun
        $rnAside = Join-Path (Split-Path $rnStStable -Parent) 'chatqd.old-1.exe'
        Check 'stage.ps1 with a run''s supervisor alive from the stable copy: the copy is renamed aside, still running, and the new build is put in its place' (
            $rnH1 -ge 1 -and $rnS1.Code -eq 0 -and $rnS1.Out -like '*set aside *chatqd.old-1.exe*' -and (Test-Path -LiteralPath $rnAside) -and
            (Get-Item -LiteralPath $rnStStable).Length -eq $rnStLen + 1 -and (Get-Item -LiteralPath $rnStVer).Length -eq $rnStLen + 1) "holders $rnH1; exit $($rnS1.Code): $($rnS1.Out)"
        # 2: held by bin/<v>
        $rnO2 = & $rnStVer run start 'ping -n 60 127.0.0.1 >nul' --name stB --root $rnStRoot | Out-String
        $rnH2 = @(Get-CimInstance Win32_Process -Filter "Name='chatqd.exe'" | Where-Object { $_.ExecutablePath -ieq $rnStVer }).Count
        & $rnStBuild 2
        $rnS2 = & $rnStRun
        Check 'stage.ps1 with a supervisor alive from bin/<version>: it stops, says the file cannot be replaced and asks what is running, and copies nothing' (
            $rnH2 -ge 1 -and $rnS2.Code -eq 1 -and $rnS2.Out -like '*differs from the build and cannot be replaced - is it running?*' -and
            (Get-Item -LiteralPath $rnStStable).Length -eq $rnStLen + 1 -and (Get-Item -LiteralPath $rnStVer).Length -eq $rnStLen + 1) "holders $rnH2; exit $($rnS2.Code): $($rnS2.Out)"
    }
    finally { Stop-RnAll }
}
