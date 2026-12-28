# tests/sections/index-sync-exe.ps1: dot-sourced by tests/run-tests.ps1 in its
# turn, never on its own - it uses what the runner and the sections before it set.

# --- Sync-ChatIndex's two engines (the overlay's --index-sync) ----------------
Section 'the chat index''s sync in the overlay''s exe'

# homes, an index and a root of this section's own, with Hangul and spaces in
# every path the exe is handed
$ixDir = Join-Path $sb (U 'index exe \uD55C\uAE00 home')
$ixClaude = Join-Path $ixDir 'claude home'
$ixCodex = Join-Path $ixDir (U 'codex \uD648')
$ixGemini = Join-Path $ixDir (U 'gemini \uD648')
$ixCopilot = Join-Path $ixDir (U 'copilot cli \uD648')
$ixData = Join-Path $ixDir 'data'
$ixNoRoot = Join-Path $ixDir 'no exe'
$ixLeaf = "bin\$($script:ChatVersion)\x86_64-pc-windows-msvc"
$null = New-Item -ItemType Directory -Path $ixData, $ixNoRoot, $ixGemini, (Join-Path $ixClaude 'projects'), (Join-Path $ixCodex 'sessions\2026\09\21') -Force
# the providers the exe reads; VS Code Copilot and antigravity are PowerShell's
$ixFour = 'claude', 'codex', 'gemini', 'copilotcli'

$null = New-FakeChat $projA 'd1d1d1d1-0000-4000-8000-000000000001' (U '\uD55C\uAE00 \uC81C\uBAA9') 2 @((U '\uCCAB \uC9C8\uBB38'), 'a second prompt') -HomeDir $ixClaude
$null = New-FakeChat $projM 'd1d1d1d1-0000-4000-8000-000000000002' 'Index exe mobile chat' 5 @('one prompt') -HomeDir $ixClaude
function New-IxRollout([string]$Id, $Cwd) {
    $meta = [ordered]@{ session_id = $Id; id = $Id; originator = 'codex_vscode' }
    if ($Cwd) { $meta['cwd'] = $Cwd }
    $at = (Get-Date).ToUniversalTime().AddHours(-3).ToString('o')
    $lines = (ConvertTo-NodeJson ([ordered]@{ timestamp = $at; type = 'session_meta'; payload = $meta })),
    (ConvertTo-NodeJson ([ordered]@{ timestamp = $at; type = 'response_item'; payload = [ordered]@{ type = 'message'; role = 'user'; content = @([ordered]@{ type = 'input_text'; text = "rollout $Id" }) } }))
    [System.IO.File]::WriteAllText((Join-Path $ixCodex "sessions\2026\09\21\rollout-2026-09-21T10-00-00-$Id.jsonl"), ($lines -join "`n") + "`n", $utf8)
}
New-IxRollout '01900000-0000-7000-8000-00000000d101' $projA
New-IxRollout '01900000-0000-7000-8000-00000000d102' $null
[System.IO.File]::WriteAllText((Join-Path $ixCodex 'session_index.jsonl'), (ConvertTo-NodeJson ([ordered]@{ id = '01900000-0000-7000-8000-00000000d101'; thread_name = (U '\uC2A4\uB808\uB4DC') })) + "`n", $utf8)
# gemini: one chat whose slug projects.json names, one with no folder. The file
# is older than both, else the one with none is read again on every sync
$ixProjects = Join-Path $ixGemini 'projects.json'
[System.IO.File]::WriteAllText($ixProjects, (Get-GmJson ([ordered]@{ projects = [ordered]@{ ($projA.ToLowerInvariant()) = 'proja' } })), $utf8)
(Get-Item -LiteralPath $ixProjects).LastWriteTime = (Get-Date).AddDays(-30)
$null = New-FakeGemini (Join-Path $ixGemini 'tmp\proja\chats') @(
    (Get-GmMeta 'e1e1e1e1-0000-4000-8000-000000000001')
    (Get-GmMsg 'm1' 1 'user' (U '\uC81C\uBBF8\uB2C8 \uC9C8\uBB38'))
    (Get-GmSet ([ordered]@{ summary = (U '\uC81C\uBBF8\uB2C8 \uC694\uC57D') }))
) 'session-2026-09-21T10-00-e1e1e1e1.jsonl'
$null = New-FakeGemini (Join-Path $ixGemini 'tmp\nowhere\chats') @(
    (Get-GmMeta 'e1e1e1e2-0000-4000-8000-000000000002')
    (Get-GmMsg 'm1' 1 'user' (U '\uD3F4\uB354 \uC5C6\uB294 \uC81C\uBBF8\uB2C8'))
) 'session-2026-09-21T11-00-e1e1e1e2.jsonl'
# copilot cli: one chat with a name and a folder, one with neither
function Set-IxYaml([string]$Id, [string[]]$Lines) {
    [System.IO.File]::WriteAllText((Join-Path $ixCopilot "session-state\$Id\workspace.yaml"), ($Lines -join "`n") + "`n", $utf8)
}
function New-IxCopilot([string]$Id, [string]$Prompt, [string[]]$Yaml) {
    $dir = Join-Path $ixCopilot "session-state\$Id"
    $null = New-Item -ItemType Directory -Path $dir -Force
    $at = (Get-Date).ToUniversalTime().AddHours(-3).ToString('o')
    $line = ConvertTo-NodeJson ([ordered]@{ type = 'user.message'; data = [ordered]@{ content = $Prompt }; timestamp = $at })
    [System.IO.File]::WriteAllText((Join-Path $dir 'events.jsonl'), "$line`n", $utf8)
    Set-IxYaml $Id $Yaml
}
$ixCoId = 'e2e2e2e2-0000-4000-8000-000000000001'
$ixCoYaml = "id: $ixCoId", "cwd: $projA", "name: $(U '\uCF54\uD30C\uC77C\uB7FF \uC774\uB984')", 'user_named: false'
New-IxCopilot $ixCoId (U '\uCF54\uD30C\uC77C\uB7FF \uC9C8\uBB38') $ixCoYaml
New-IxCopilot 'e2e2e2e2-0000-4000-8000-000000000002' (U '\uD3F4\uB354 \uC5C6\uB294 \uCF54\uD30C\uC77C\uB7FF') @('id: e2e2e2e2-0000-4000-8000-000000000002')

$ixWas = @{
    Index = $script:ChatIndexPath; Tomb = $script:ChatTombPath; Claude = $script:ChatClaudeHome; Codex = $script:ChatCodexHome
    ClaudeRoot = $script:ChatProviders['claude'].Root; CodexRoot = $script:ChatProviders['codex'].Root
    Gemini = $script:ChatGeminiHome; Copilot = $script:ChatCopilotCliHome; GeminiRoots = $script:ChatGeminiRoots; GeminiRootsAt = $script:ChatGeminiRootsAt
    GeminiRoot = $script:ChatProviders['gemini'].Root; CopilotCliRoot = $script:ChatProviders['copilotcli'].Root; CodeRoot = $script:ChatProviders['copilot'].Root
    Root = $script:ChatRoot; Seconds = $script:ChatIndexExeSeconds; Format = $script:ChatIndexFormat
    Windows = $script:ChatqIsWindows; Engine = $env:CHATQ_ENGINE_INDEX; Read = $script:ChatIndexRead
}
$ixPsBody = ${function:Sync-ChatIndexPs}
$ixRun = ${function:Invoke-ChatqProcess}
# each call of the PowerShell body, by the names it was given and -Force, each
# start of an exe with how it ended, and each parse of the index
$script:ixPs = [System.Collections.Generic.List[string]]::new()
$script:ixExe = [System.Collections.Generic.List[object]]::new()
$script:ixReads = 0

function Reset-Ix {
    Remove-Item -LiteralPath $script:ChatIndexPath -Force -Recurse -EA SilentlyContinue
    $script:ChatIndexStamp = $null
    $script:ChatIndexCache = @()
    $script:ChatCodexNames = $null
    $script:ChatGeminiRoots = $null
    $script:ChatGeminiRootsAt = 0
    $script:ChatIndexExeRefused = $null
    $script:ixPs.Clear()
    $script:ixExe.Clear()
}
# every field of each row, in the rows' order
function Get-IxText($Rows) {
    @(foreach ($r in $Rows) {
            @($r.Provider, $r.Path, $r.Size, $r.Mtime, $r.Id, $r.Title, $r.Titled, $r.Group, "$($r.Cwd)", [bool]$r.NoCwd, [bool]$r.Hidden, $r.When, (@($r.First) -join '~'), (@($r.Last) -join '~')) -join '|'
        }) -join "`n"
}
function Get-IxBytes { if (Test-Path -LiteralPath $script:ChatIndexPath) { [Convert]::ToBase64String([System.IO.File]::ReadAllBytes($script:ChatIndexPath)) } else { '' } }
function Get-IxOf($Rows, [string]$Name) { Get-IxText @($Rows | Where-Object { $_.Provider -eq $Name }) }
# the providers of $Rows, a run of one said once
function Get-IxOrder($Rows) {
    $seen = [System.Collections.Generic.List[string]]::new()
    foreach ($r in $Rows) { if (-not $seen.Count -or $seen[$seen.Count - 1] -ne $r.Provider) { $seen.Add($r.Provider) } }
    $seen -join ','
}
# a pass of the PowerShell body alone, over no index: what every fallback must
# come to
function Get-IxPure([string[]]$Provider) {
    Reset-Ix
    $rows = @(& $ixPsBody -Provider $Provider)
    @{ Rows = $rows; Text = (Get-IxText $rows); Bytes = (Get-IxBytes) }
}
function Test-IxFallback([string]$Name, $Pure, [int]$Starts) {
    $got = @(Sync-ChatIndex -Provider $ixFour)
    Check $Name ((Get-IxText $got) -eq $Pure.Text -and (Get-IxBytes) -eq $Pure.Bytes -and ($script:ixPs -join ';') -eq ($ixFour -join ',') -and $script:ixExe.Count -eq $Starts) `
        "rows $($got.Count), ps '$($script:ixPs -join ';')', starts $($script:ixExe.Count), exit $(@($script:ixExe | ForEach-Object Code) -join ',')"
}

try {
    $script:ChatIndexPath = Join-Path $ixData 'chat-index.csv'
    $script:ChatTombPath = Join-Path $ixData 'rewritten.txt'
    $script:ChatClaudeHome = $ixClaude
    $script:ChatCodexHome = $ixCodex
    $script:ChatProviders['claude'].Root = Join-Path $ixClaude 'projects'
    $script:ChatProviders['codex'].Root = Join-Path $ixCodex 'sessions'
    $script:ChatGeminiHome = $ixGemini
    $script:ChatCopilotCliHome = $ixCopilot
    $script:ChatProviders['gemini'].Root = Join-Path $ixGemini 'tmp'
    $script:ChatProviders['copilotcli'].Root = Join-Path $ixCopilot 'session-state'
    Remove-Item env:CHATQ_ENGINE_INDEX -EA SilentlyContinue
    $script:ChatIndexRead = { param([string]$Path, [string]$Sep) $script:ixReads++; & $ixWas.Read $Path $Sep }
    function Sync-ChatIndexPs {
        param([string[]]$Provider, [switch]$Force)
        $script:ixPs.Add(($Provider -join ',') + $(if ($Force) { ' -Force' }))
        & $ixPsBody -Provider $Provider -Force:$Force
    }
    function Invoke-ChatqProcess {
        param([string]$Exe, [string[]]$ArgList, [int]$TimeoutSec, [scriptblock]$OnLine)
        $r = & $ixRun -Exe $Exe -ArgList $ArgList -TimeoutSec $TimeoutSec -OnLine $OnLine
        $script:ixExe.Add([pscustomobject]@{ ArgList = $ArgList; Code = $r.ExitCode; Stopped = $r.Stopped; Pid = $r.Pid })
        Write-Host "  [exe] $(Split-Path $Exe -Leaf) $($ArgList[0]) --provider $($ArgList[-1]): exit $($r.ExitCode) $($r.Stopped)" -ForegroundColor DarkGray
        $r
    }
    $ixPure = Get-IxPure $ixFour
    $ixHangul = @((U '\uD55C\uAE00 \uC81C\uBAA9'), (U '\uC2A4\uB808\uB4DC'), (U '\uC81C\uBBF8\uB2C8 \uC694\uC57D'), (U '\uCF54\uD30C\uC77C\uB7FF \uC774\uB984'))
    $ixFolders = @(foreach ($n in 'gemini', 'copilotcli') { @($ixPure.Rows | Where-Object { $_.Provider -eq $n -and $_.Cwd }).Count })
    Check 'the chats of this section: two of each of the four, Hangul in them, one of gemini''s and of copilot cli''s with no folder' (
        $ixPure.Rows.Count -eq 8 -and -not @($ixHangul | Where-Object { -not $ixPure.Text.Contains($_) }) -and ($ixFolders -join ',') -eq '1,1') "folders $($ixFolders -join ','): $($ixPure.Text)"

    # --- the real exe -----------------------------------------------------------
    if (-not $suiteOverlay) {
        Write-Host '  skip  index-sync-exe: no -Overlay <chatq-overlay.exe>, so the real exe is not run (parity, an unchanged run, -Force, a Copilot rename, names in another case, mixed calls, an unknown name, a refused format)' -ForegroundColor Yellow
    }
    else {
        $ixRoot = Join-Path $ixDir 'root'
        $null = New-Item -ItemType Directory -Path (Join-Path $ixRoot $ixLeaf) -Force
        Copy-Item -LiteralPath $suiteOverlay -Destination (Join-Path $ixRoot "$ixLeaf\chatq-overlay.exe")
        $script:ChatRoot = $ixRoot

        Reset-Ix
        $ixGot = @(Sync-ChatIndex -Provider $ixFour)
        Check 'the exe does a sync of its four providers, and the PowerShell body does not run' ($script:ixExe.Count -eq 1 -and $script:ixExe[0].Code -eq 0 -and -not $script:ixPs.Count) "starts $($script:ixExe.Count), exit $(@($script:ixExe | ForEach-Object Code) -join ','), ps '$($script:ixPs -join ';')'"
        Check 'its rows are the PowerShell body''s, in the same order' ((Get-IxText $ixGot) -eq $ixPure.Text) "$(Get-IxText $ixGot)`n-- against --`n$($ixPure.Text)"
        # the exe writes Windows PowerShell 5.1's form, with its byte-order mark;
        # pwsh 7's own has none
        if ($PSVersionTable.PSVersion.Major -lt 6) { Check 'and its file is the PowerShell body''s, byte for byte' ($ixPure.Bytes -and (Get-IxBytes) -eq $ixPure.Bytes) }
        else { Check 'and its file is in 5.1''s form, with a byte-order mark' ([System.IO.File]::ReadAllBytes($script:ChatIndexPath)[0] -eq 0xEF) }
        $ixFile = Get-IxBytes

        $script:ixExe.Clear()
        $script:ixReads = 0
        $ixAgain = @(Sync-ChatIndex -Provider $ixFour)
        Check 'nothing changed: the exe again, the same rows, the file as it was and not parsed again' ($script:ixExe.Count -eq 1 -and -not $script:ixPs.Count -and -not $script:ixReads -and (Get-IxText $ixAgain) -eq $ixPure.Text -and (Get-IxBytes) -eq $ixFile) "$($ixAgain.Count) rows, $($script:ixReads) parses"

        $script:ixExe.Clear()
        $ixForced = @(Sync-ChatIndex -Provider copilotcli, gemini, codex, claude -Force)
        $ixBad = @($ixFour | Where-Object { (Get-IxOf $ixForced $_) -ne (Get-IxOf $ixPure.Rows $_) })
        Check '-Force goes to the exe, and the rows come in the order asked' ($script:ixExe.Count -eq 1 -and $script:ixExe[0].ArgList -contains '--force' -and -not $script:ixPs.Count -and
            (Get-IxOrder $ixForced) -eq 'copilotcli,gemini,codex,claude' -and -not $ixBad) "$(Get-IxOrder $ixForced), $($ixForced.Count) rows, differ: $($ixBad -join ',')"

        # the chat's own file stays as it was: workspace.yaml alone says so
        $ixNewName = U '\uC0C8 \uC774\uB984'
        Set-IxYaml $ixCoId ($ixCoYaml[0], $ixCoYaml[1], "name: $ixNewName", 'user_named: true')
        $script:ixExe.Clear()
        $ixRenamed = @(Sync-ChatIndex -Provider copilotcli)
        $ixRow = @($ixRenamed | Where-Object { $_.Id -eq $ixCoId })
        $ixByExe = $script:ixExe.Count -eq 1 -and $script:ixExe[0].Code -eq 0 -and -not $script:ixPs.Count
        $ixNamed = Get-IxPure copilotcli
        Check 'a Copilot rename in workspace.yaml alone is seen through the exe' ($ixByExe -and $ixRow[0].Title -ceq $ixNewName -and $ixRow[0].Titled -eq 'renamed' -and (Get-IxText $ixRenamed) -eq $ixNamed.Text) "$(Get-IxText $ixRenamed)`n-- against --`n$($ixNamed.Text)"
        Set-IxYaml $ixCoId $ixCoYaml

        Reset-Ix
        $ixTwice = @(Sync-ChatIndex -Provider CLAUDE, claude)
        Check 'a name in another case, given twice, is asked once' ($script:ixExe.Count -eq 1 -and $script:ixExe[0].ArgList[-1] -ceq 'claude' -and (Get-IxText $ixTwice) -eq (Get-IxOf $ixPure.Rows claude)) "$(@($script:ixExe | ForEach-Object { $_.ArgList[-1] }) -join ';'), $($ixTwice.Count) rows"

        # both engines in one call: their rows per provider as one pass has them
        foreach ($ixAsk in @(, @('antigravity', 'claude')) + @(, @())) {
            $ixNames = if ($ixAsk.Count) { $ixAsk } else { @($script:ChatProviders.Keys) }
            $ixAll = Get-IxPure $ixAsk
            Reset-Ix
            $ixMixed = if ($ixAsk.Count) { @(Sync-ChatIndex -Provider $ixAsk) } else { @(Sync-ChatIndex) }
            $ixBad = @($ixNames | Where-Object { (Get-IxOf $ixMixed $_) -ne (Get-IxOf $ixAll.Rows $_) })
            $ixOwn = @($ixNames | Where-Object { $ixFour -notcontains $_ }) -join ','
            $ixWant = @($ixNames | Where-Object { $name = $_; @($ixAll.Rows | Where-Object { $_.Provider -eq $name }).Count }) -join ','
            $ixWhat = if ($ixAsk.Count) { $ixAsk -join ' and ' } else { 'every provider' }
            Check "$ixWhat in one call: each provider's rows as one pass has them, in the order asked" (
                $script:ixExe.Count -eq 1 -and $script:ixExe[0].Code -eq 0 -and ($script:ixPs -join ';') -eq $ixOwn -and -not $ixBad -and (Get-IxOrder $ixMixed) -eq $ixWant -and $ixWant -like '*antigravity*') `
                "differ: $($ixBad -join ','); order $(Get-IxOrder $ixMixed) for $ixWant; ps '$($script:ixPs -join ';')'"
            Check "  and the index holds them all" (@(Get-ChatIndex).Count -eq $ixAll.Rows.Count) "$(@(Get-ChatIndex).Count) of $($ixAll.Rows.Count)"
        }

        Reset-Ix
        $ixSaid = @(Sync-ChatIndex -Provider claude, nope 3>&1)
        $ixWarned = @($ixSaid | Where-Object { $_ -is [System.Management.Automation.WarningRecord] } | ForEach-Object Message)
        $ixKept = @($ixSaid | Where-Object { $_ -isnot [System.Management.Automation.WarningRecord] })
        Check 'an unknown name still warns, and the exe does the known one' ($script:ixExe.Count -eq 1 -and ($ixWarned -join ';') -eq "unknown provider 'nope'" -and (Get-IxText $ixKept) -eq (Get-IxOf $ixPure.Rows claude)) "$($ixWarned -join ';') / $($ixKept.Count) rows"

        $script:ChatIndexFormat = 99
        Reset-Ix
        Test-IxFallback 'another row format: exit 3, and the PowerShell body''s rows and file' $ixPure 1
        $script:ixPs.Clear()
        Test-IxFallback 'and an exe that refused is not started again' $ixPure 1
        $script:ChatIndexFormat = $ixWas.Format
    }

    # --- no exe, and exes that fail ---------------------------------------------
    $script:ChatRoot = $ixNoRoot
    Reset-Ix
    Test-IxFallback 'no exe: the PowerShell body, with nothing started' $ixPure 0

    # a stand-in exe: it notes what it was given in ran.txt, then sleeps, says
    # a line and exits as does.txt beside it tells
    $ixCsc = Join-Path $env:windir 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    $ixFake = Join-Path $ixDir 'fake\stand-in.exe'
    if (Test-Path -LiteralPath $ixCsc) {
        $null = New-Item -ItemType Directory -Path (Split-Path $ixFake -Parent) -Force
        $ixSrc = Join-Path $ixDir 'fake\stand-in.cs'
        [System.IO.File]::WriteAllText($ixSrc, @'
using System;
using System.IO;
using System.Text;
static class StandIn {
    static int Main(string[] a) {
        var utf8 = new UTF8Encoding(false);
        var dir = AppDomain.CurrentDomain.BaseDirectory;
        File.AppendAllText(Path.Combine(dir, "ran.txt"), string.Join("\n", a) + "\n", utf8);
        var does = File.ReadAllLines(Path.Combine(dir, "does.txt"));
        System.Threading.Thread.Sleep(int.Parse(does[0]));
        var line = utf8.GetBytes(does[2] + "\n");
        using (var o = Console.OpenStandardOutput()) o.Write(line, 0, line.Length);
        return int.Parse(does[1]);
    }
}
'@, $utf8)
        $null = & $ixCsc /nologo /target:winexe "/out:$ixFake" $ixSrc 2>&1
    }
    if (-not (Test-Path -LiteralPath $ixFake)) {
        Write-Host "  skip  index-sync-exe: no csc.exe at $ixCsc to build the stand-in exes (exit codes, rubbish, a hang, a tombstone, -Force on a fallback, CHATQ_ENGINE_INDEX=ps, no Windows, a renamed index)" -ForegroundColor Yellow
    }
    else {
        $ixFakeRoot = Join-Path $ixDir 'fake root'
        $ixFakeBin = Join-Path $ixFakeRoot $ixLeaf
        $ixOtherBin = Join-Path $ixFakeRoot 'bin\0.0.1\x86_64-pc-windows-msvc'
        $null = New-Item -ItemType Directory -Path $ixFakeBin, $ixOtherBin -Force
        Copy-Item -LiteralPath $ixFake -Destination (Join-Path $ixOtherBin 'chatq-overlay.exe')
        $script:ChatRoot = $ixFakeRoot
        function Set-IxDoes([int]$Exit, [string]$Line, [int]$SleepMs = 0) {
            [System.IO.File]::WriteAllText((Join-Path $ixFakeBin 'does.txt'), "$SleepMs`n$Exit`n$Line`n", $utf8)
        }
        Reset-Ix
        Test-IxFallback 'an exe of another version alone is none' $ixPure 0
        Copy-Item -LiteralPath $ixFake -Destination (Join-Path $ixFakeBin 'chatq-overlay.exe')

        # an exe is there to start, and none of these three starts it
        Set-IxDoes 0 '{"fresh":0,"wrote":false,"took":0,"rows":0,"saveError":null}'
        $env:CHATQ_ENGINE_INDEX = 'ps'
        Reset-Ix
        Test-IxFallback 'CHATQ_ENGINE_INDEX=ps: no exe' $ixPure 0
        Remove-Item env:CHATQ_ENGINE_INDEX

        $script:ChatqIsWindows = $false
        Reset-Ix
        Test-IxFallback 'no exe but on Windows' $ixPure 0
        $script:ChatqIsWindows = $ixWas.Windows

        $script:ChatIndexPath = Join-Path $ixData 'renamed-index.csv'
        Reset-Ix
        Test-IxFallback 'an index by another name stays with PowerShell, which writes it' $ixPure 0
        Reset-Ix
        $script:ChatIndexPath = Join-Path $ixData 'chat-index.csv'

        # an index already read: parsed again only where the exe wrote it
        Reset-Ix
        $null = @(& $ixPsBody -Provider $ixFour)
        $null = @(Get-ChatIndex)
        foreach ($ixWrote in $false, $true) {
            Set-IxDoes 0 "{`"fresh`":0,`"wrote`":$("$ixWrote".ToLower()),`"took`":0,`"rows`":8,`"saveError`":null}"
            $script:ixExe.Clear()
            $script:ixReads = 0
            $ixHeld = @(Sync-ChatIndex -Provider $ixFour)
            $ixWhat = if ($ixWrote) { 'an exe that wrote: the index is parsed again, its stamp the same' } else { 'an exe that wrote nothing: the index is not parsed again' }
            Check $ixWhat ($script:ixExe.Count -eq 1 -and -not $script:ixPs.Count -and $script:ixReads -eq [int]$ixWrote -and (Get-IxText $ixHeld) -eq $ixPure.Text) "$($script:ixReads) parses, $($ixHeld.Count) rows, ps '$($script:ixPs -join ';')'"
        }

        Set-IxDoes 1 ''
        Reset-Ix
        $null = @(Sync-ChatIndex -Provider $ixFour -Force)
        Check '-Force goes on to the PowerShell body when the exe fails' ($script:ixExe.Count -eq 1 -and ($script:ixPs -join ';') -eq "$($ixFour -join ',') -Force") "starts $($script:ixExe.Count), ps '$($script:ixPs -join ';')'"
        Set-IxDoes 0 '{"fresh":0,"wrote":false,"took":0,"rows":0,"saveError":null}'
        Reset-Ix
        $null = @(Sync-ChatIndex -Provider antigravity, claude -Force)
        Check '-Force goes to both halves of a mixed call' ($script:ixExe.Count -eq 1 -and $script:ixExe[0].ArgList -contains '--force' -and $script:ixExe[0].ArgList[-1] -ceq 'claude' -and ($script:ixPs -join ';') -eq 'antigravity -Force') "asked $(@($script:ixExe | ForEach-Object { $_.ArgList[-1] }) -join ';'), ps '$($script:ixPs -join ';')'"

        # an index is there to read, so only the exit code says the run failed
        Set-IxDoes 1 '{"fresh":8,"wrote":false,"took":0,"rows":8,"saveError":"held"}'
        Reset-Ix
        $null = @(& $ixPsBody -Provider $ixFour)
        Test-IxFallback 'exit 1, a save that failed: the PowerShell body, though there is an index to read' $ixPure 1
        $ixRan = "`n" + [System.IO.File]::ReadAllText((Join-Path $ixFakeBin 'ran.txt'), $utf8)
        $ixGiven = [ordered]@{ '--data' = $ixData; '--claude-home' = $ixClaude; '--codex-home' = $ixCodex; '--gemini-home' = $ixGemini; '--copilot-home' = $ixCopilot }
        $ixMissed = @($ixGiven.Keys | Where-Object { -not $ixRan.Contains("`n$_`n$($ixGiven[$_])`n") })
        Check 'the exe was given each folder under its own option, whole, Hangul and spaces and all' (-not $ixMissed) "missed $($ixMissed -join ','): $($ixRan -replace "`n", ' | ')"
        $script:ixPs.Clear()
        Test-IxFallback 'and after exit 1 it is started again' $ixPure 2

        foreach ($ixCode in 101, 3, 64) {
            Set-IxDoes $ixCode ''
            Reset-Ix
            Test-IxFallback "exit ${ixCode}: the PowerShell body" $ixPure 1
            $script:ixPs.Clear()
            Test-IxFallback "and after exit $ixCode it is not started again" $ixPure 1
        }

        Set-IxDoes 0 'not a line of JSON'
        Reset-Ix
        Test-IxFallback 'rubbish: the PowerShell body' $ixPure 1
        $script:ixPs.Clear()
        Test-IxFallback 'and after rubbish it is started again' $ixPure 2
        Set-IxDoes 0 '{"fresh":0}'
        Reset-Ix
        Test-IxFallback 'a line with no row count: the PowerShell body' $ixPure 1
        Set-IxDoes 0 '{"fresh":4,"wrote":true,"took":0,"rows":4,"saveError":null}'
        Reset-Ix
        Test-IxFallback 'rows counted and none to read back: the PowerShell body' $ixPure 1
        Set-IxDoes 0 '{"fresh":0,"wrote":false,"took":0,"rows":0,"saveError":null}'
        Reset-Ix
        $ixNone = @(Sync-ChatIndex -Provider $ixFour)
        Check 'none counted and none read is an answer: no second pass' ($script:ixExe.Count -eq 1 -and -not $script:ixPs.Count -and -not $ixNone.Count) "starts $($script:ixExe.Count), ps '$($script:ixPs -join ';')', $($ixNone.Count) rows"

        $script:ChatIndexExeSeconds = 2
        Set-IxDoes 0 '{}' 60000
        Reset-Ix
        $ixClock = [Diagnostics.Stopwatch]::StartNew()
        Test-IxFallback 'a hang is ended at the time limit: the PowerShell body' $ixPure 1
        $ixTook = $ixClock.Elapsed.TotalSeconds
        Check 'in seconds, and the exe is gone' ($ixTook -lt 30 -and $script:ixExe[0].Stopped -eq 'timeout' -and -not (Get-Process -Id $script:ixExe[0].Pid -EA SilentlyContinue)) "$ixTook s, $($script:ixExe[0].Stopped)"
        $script:ChatIndexExeSeconds = $ixWas.Seconds
        $script:ixPs.Clear()
        Test-IxFallback 'and after a hang it is not started again' $ixPure 1

        # the front's own Clear-ChatTombstones: the exe knows no VS Code Copilot
        # root, so where it does the whole call only the shell takes that stub
        $ixStub = Join-Path $ixDir 'code\chatSessions\e3e3e3e3-0000-4000-8000-000000000001.json'
        $null = New-Item -ItemType Directory -Path (Split-Path $ixStub -Parent) -Force
        [System.IO.File]::WriteAllText($ixStub, '{"version":3,"requests":[]}', $utf8)
        $script:ChatProviders['copilot'].Root = Join-Path $ixDir 'code'
        Set-IxDoes 0 '{"fresh":0,"wrote":false,"took":0,"rows":0,"saveError":null}'
        Reset-Ix
        # with a byte-order mark, so 5.1 reads the path's Hangul back
        [System.IO.File]::WriteAllText($script:ChatTombPath, "$((Get-Date).ToString('o'))`t$ixStub`r`n", [System.Text.Encoding]::UTF8)
        $null = @(Sync-ChatIndex -Provider $ixFour)
        Check 'a deleted chat the window wrote back is taken by the shell, in a call the exe does whole' ($script:ixExe.Count -eq 1 -and -not $script:ixPs.Count -and -not (Test-Path -LiteralPath $ixStub)) "starts $($script:ixExe.Count), ps '$($script:ixPs -join ';')', stub there $(Test-Path -LiteralPath $ixStub)"

        # a file that is no program: the start itself throws
        [System.IO.File]::WriteAllText((Join-Path $ixFakeBin 'chatq-overlay.exe'), 'half a copy', $utf8)
        Reset-Ix
        Test-IxFallback 'an exe that does not start: the PowerShell body' $ixPure 0
        Check 'and it is not held to have refused' (-not $script:ChatIndexExeRefused) "$script:ChatIndexExeRefused"
    }
}
finally {
    ${function:Sync-ChatIndexPs} = $ixPsBody
    ${function:Invoke-ChatqProcess} = $ixRun
    $script:ChatIndexPath = $ixWas.Index
    $script:ChatTombPath = $ixWas.Tomb
    $script:ChatClaudeHome = $ixWas.Claude
    $script:ChatCodexHome = $ixWas.Codex
    $script:ChatProviders['claude'].Root = $ixWas.ClaudeRoot
    $script:ChatProviders['codex'].Root = $ixWas.CodexRoot
    $script:ChatGeminiHome = $ixWas.Gemini
    $script:ChatCopilotCliHome = $ixWas.Copilot
    $script:ChatProviders['gemini'].Root = $ixWas.GeminiRoot
    $script:ChatProviders['copilotcli'].Root = $ixWas.CopilotCliRoot
    $script:ChatProviders['copilot'].Root = $ixWas.CodeRoot
    $script:ChatGeminiRoots = $ixWas.GeminiRoots
    $script:ChatGeminiRootsAt = $ixWas.GeminiRootsAt
    $script:ChatRoot = $ixWas.Root
    $script:ChatIndexExeSeconds = $ixWas.Seconds
    $script:ChatIndexFormat = $ixWas.Format
    $script:ChatqIsWindows = $ixWas.Windows
    $env:CHATQ_ENGINE_INDEX = $ixWas.Engine
    $script:ChatIndexRead = $ixWas.Read
    $script:ChatIndexExeRefused = $null
    $script:ChatIndexStamp = $null
    $script:ChatIndexCache = @()
    $script:ChatCodexNames = $null
}
