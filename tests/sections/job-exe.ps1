# tests/sections/job-exe.ps1: dot-sourced by tests/run-tests.ps1 in its
# turn, never on its own - it uses what the runner and the sections before it set.

# --- chatq's job: PowerShell's writer and chatqd's (`job`) --------------------
Section 'chatq''s job in chatqd.exe'

# a data folder of this section's own, with Hangul and spaces in the root the
# exe is handed, so no other section's jobs are counted here
$jxDir = Join-Path $sb (U 'job exe \uD55C\uAE00 home')
$jxRoot = Join-Path $jxDir 'tool root'
$jxProj = Join-Path $jxDir (U '\uD504\uB85C\uC81D\uD2B8 one')
$null = New-Item -ItemType Directory -Path (Join-Path $jxRoot 'data'), $jxProj -Force

$jxWas = @{}
foreach ($n in 'ChatRoot', 'ChatqData', 'ChatqQueueDir', 'ChatqLogDir', 'ChatqSeqLockPath', 'ChatqHeldTitlesPath', 'ChatqBoardPath', 'ChatqStatePath', 'ChatqJobExeSeconds') {
    $jxWas[$n] = Get-Variable -Name $n -Scope Script -ValueOnly
}
$jxEnv = @{ Chatqd = $env:CHATQ_CHATQD; Engine = $env:CHATQ_ENGINE_JOBS }
$jxRun = ${function:Invoke-ChatqProcess}
$jxWatch = ${function:Start-ChatqWatcher}
$jxEditor = ${function:Invoke-ChatqEditor}
# what the editor's tab does: $jxInTab first, then $jxText is written
$script:jxText = ''
$script:jxInTab = $null
$jxMade = [System.Collections.Generic.List[string]]::new()
$script:jxStarts = [System.Collections.Generic.List[object]]::new()
$script:jxWatched = 0
$jxDoubt = 'chatq''s program ended without an answer - the prompt may be queued. Look at chatqlist before you send it again.'

function Get-JxCount { @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter '*.json' -EA SilentlyContinue).Count }
function Clear-JxQueue { Remove-Item -LiteralPath $script:ChatqQueueDir -Recurse -Force -EA SilentlyContinue }
# chatq run over an empty queue: what it printed, how many jobs it left, how
# often an exe was started and the watcher asked for
function Invoke-Jx([hashtable]$A, [string]$Target = $idCard.Substring(0, 8)) {
    Clear-JxQueue
    $script:jxStarts.Clear()
    $script:jxWatched = 0
    # -New's name is chatq's positional word too, and may be left out
    $words = @($Target | Where-Object { $_ })
    $said = (chatq @words @A 6>&1 | Out-String -Width 4000)
    [pscustomobject]@{ Said = $said; Jobs = (Get-JxCount); Starts = $script:jxStarts.Count; Watched = $script:jxWatched }
}
function Test-Jx([string]$Name, $Got, [int]$Jobs, [int]$Starts) {
    Check $Name ($Got.Jobs -eq $Jobs -and $Got.Starts -eq $Starts) "jobs $($Got.Jobs), starts $($Got.Starts): $($Got.Said)"
}

try {
    $script:ChatRoot = $jxRoot
    $script:ChatqData = Join-Path $jxRoot 'data'
    $script:ChatqQueueDir = Join-Path $script:ChatqData 'queue'
    $script:ChatqLogDir = Join-Path $script:ChatqData 'logs'
    $script:ChatqSeqLockPath = Join-Path $script:ChatqData 'job-numbers.lock'
    $script:ChatqHeldTitlesPath = Join-Path $script:ChatqData 'held-titles.json'
    $script:ChatqBoardPath = Join-Path $script:ChatqData 'queue.md'
    $script:ChatqStatePath = Join-Path $script:ChatqData 'state.json'
    Remove-Item env:CHATQ_ENGINE_JOBS -EA SilentlyContinue
    $script:ChatqJobExeRefused = $null
    ${function:Start-ChatqWatcher} = { param([string]$Wake) $script:jxWatched++; $true }
    ${function:Invoke-ChatqEditor} = {
        param([string]$Path, [switch]$NoWait)
        if ($script:jxInTab) { & $script:jxInTab $Path }
        [System.IO.File]::AppendAllText($Path, $script:jxText, $utf8)
    }
    function Get-JxVerbs { @($script:jxStarts | ForEach-Object { $_.ArgList[1] }) -join ',' }
    function Get-JxQueueNames { @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Recurse -Force -EA SilentlyContinue | ForEach-Object Name) }

    # a file that is no program: the start itself throws. Invoke-ChatqProcess
    # as it is, which is what has to tell that from a run that went wrong
    $jxBroken = Join-Path $jxDir 'half a copy.exe'
    [System.IO.File]::WriteAllText($jxBroken, 'half a copy', $utf8)
    $env:CHATQ_CHATQD = $jxBroken
    $jx = Invoke-Jx @{ Prompt = 'go' }
    Check 'an exe that does not start: PowerShell writes the job, and nothing is said of a doubt' (
        $jx.Jobs -eq 1 -and $jx.Said -match 'queued #' -and -not $jx.Said.Contains($jxDoubt) -and -not $script:ChatqJobExeRefused) "jobs $($jx.Jobs): $($jx.Said)"

    function Invoke-ChatqProcess {
        param([string]$Exe, [string[]]$ArgList, [string]$StdIn, [int]$TimeoutSec, [switch]$TimedStdIn, [scriptblock]$OnLine, [scriptblock]$OnSpawn,
            [string]$WorkDir, [hashtable]$SetEnv, [string]$LogPath, [scriptblock]$OnTick)
        $jxR = & $jxRun @PSBoundParameters
        if ($ArgList[0] -eq 'job') { $script:jxStarts.Add([pscustomobject]@{ ArgList = $ArgList; StdIn = $StdIn; Code = $jxR.ExitCode; Stopped = $jxR.Stopped; Pid = $jxR.Pid }) }
        $jxR
    }

    # --- with no exe started ----------------------------------------------------
    $env:CHATQ_CHATQD = Join-Path $jxDir 'no such exe.exe'
    Test-Jx 'no exe: PowerShell writes the job' (Invoke-Jx @{ Prompt = 'go' }) 1 0

    # --- a stand-in exe -----------------------------------------------------------
    # it reads its stdin, sleeps, copies a file where it is told, says a line
    # and exits, all as does.txt beside it has it
    $jxCsc = Join-Path $env:windir 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    $jxFake = Join-Path $jxDir 'stand-in.exe'
    if (Test-Path -LiteralPath $jxCsc) {
        $jxSrc = Join-Path $jxDir 'stand-in.cs'
        [System.IO.File]::WriteAllText($jxSrc, @'
using System;
using System.IO;
using System.Text;
static class StandIn {
    static int Main(string[] a) {
        var utf8 = new UTF8Encoding(false);
        var does = File.ReadAllLines(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "does.txt"), utf8);
        // deaf: the wait comes before stdin is read
        bool deaf = does.Length > 5 && does[5] == "deaf";
        if (deaf) System.Threading.Thread.Sleep(int.Parse(does[0]));
        using (var i = Console.OpenStandardInput()) i.CopyTo(Stream.Null);
        if (!deaf) System.Threading.Thread.Sleep(int.Parse(does[0]));
        if (does[3].Length > 0) {
            Directory.CreateDirectory(Path.GetDirectoryName(does[4]));
            File.Copy(does[3], does[4], true);
        }
        var line = utf8.GetBytes(does[2] + "\n");
        using (var o = Console.OpenStandardOutput()) o.Write(line, 0, line.Length);
        return int.Parse(does[1]);
    }
}
'@, $utf8)
        $null = & $jxCsc /nologo /target:winexe "/out:$jxFake" $jxSrc 2>&1
    }
    if (-not (Test-Path -LiteralPath $jxFake)) {
        Write-Host "  skip  job-exe: no csc.exe at $jxCsc to build the stand-in exe (exit codes, a doubt, a hang, CHATQ_ENGINE_JOBS=ps)" -ForegroundColor Yellow
    }
    else {
        function Set-JxDoes([int]$Exit, [string]$Line, [int]$SleepMs = 0, [string]$From = '', [string]$To = '', [string]$How = '') {
            [System.IO.File]::WriteAllText((Join-Path $jxDir 'does.txt'), "$SleepMs`n$Exit`n$Line`n$From`n$To`n$How`n", $utf8)
        }
        $env:CHATQ_CHATQD = $jxFake

        # an exe is there to start, and none of these starts it
        Set-JxDoes 1 '{"error":"the stand-in was started"}'
        $env:CHATQ_ENGINE_JOBS = 'ps'
        Test-Jx 'CHATQ_ENGINE_JOBS=ps: PowerShell writes the job' (Invoke-Jx @{ Prompt = 'go' }) 1 0
        Remove-Item env:CHATQ_ENGINE_JOBS
        $script:ChatqQueueDir = Join-Path $jxDir 'queue elsewhere'
        Test-Jx 'a queue folder that is not the root''s data\queue: PowerShell, which writes there' (Invoke-Jx @{ Prompt = 'go' }) 1 0
        Clear-JxQueue
        $script:ChatqQueueDir = Join-Path $script:ChatqData 'queue'
        $script:ChatqClipboardSeam = { [pscustomobject]@{ Image = [byte[]](0x89, 0x50, 0x4E, 0x47, 9, 9); Files = @(); Text = $null } }
        try { Test-Jx 'a pasted image: PowerShell' (Invoke-Jx @{ Prompt = 'look'; Paste = $true }) 1 0 }
        finally { $script:ChatqClipboardSeam = $null }

        # agy's and copilot's new chats are PowerShell's to describe
        foreach ($jxProv in 'antigravity', 'copilotcli') {
            Test-Jx "a new $jxProv chat: PowerShell" (Invoke-Jx @{ New = $jxProj; Prompt = 'go'; Provider = $jxProv } 'a title') 1 0
        }
        Set-JxDoes 101 ''
        $jx = Invoke-Jx @{ New = $jxProj; Prompt = 'go' } 'a title'
        Check 'a new Claude chat goes to the exe: its doubt is said, and no job written here' ($jx.Jobs -eq 0 -and $jx.Starts -eq 1 -and -not $jx.Watched -and $jx.Said.Contains($jxDoubt)) "exit $(@($script:jxStarts | ForEach-Object Code) -join ','), jobs $($jx.Jobs), starts $($jx.Starts): $($jx.Said)"

        # no job was written: PowerShell does it
        Set-JxDoes 2 '{"step":"a case the stand-in leaves"}'
        $jx = Invoke-Jx @{ Prompt = 'go' }
        Check 'exit 2: PowerShell writes the job, once' ($jx.Jobs -eq 1 -and $jx.Starts -eq 1 -and $jx.Said -match 'queued #') "jobs $($jx.Jobs), starts $($jx.Starts): $($jx.Said)"
        Test-Jx 'and after exit 2 the exe is started again' (Invoke-Jx @{ Prompt = 'go' }) 1 1
        foreach ($jxCode in 3, 64) {
            $script:ChatqJobExeRefused = $null
            Set-JxDoes $jxCode ''
            Test-Jx "exit ${jxCode}: PowerShell writes the job" (Invoke-Jx @{ Prompt = 'go' }) 1 1
            Test-Jx "and after exit $jxCode the exe is not started again" (Invoke-Jx @{ Prompt = 'go' }) 1 0
        }
        $script:ChatqJobExeRefused = $null

        # exit 1 with its reason: said, and that is the end
        Set-JxDoes 1 '{"error":"a reason of the stand-in''s - nothing queued"}'
        $jx = Invoke-Jx @{ Prompt = 'go' }
        Check 'exit 1: its words, no job, no watcher' ($jx.Jobs -eq 0 -and $jx.Starts -eq 1 -and -not $jx.Watched -and $jx.Said.Contains('  a reason of the stand-in''s - nothing queued') -and -not $jx.Said.Contains('queued #')) "jobs $($jx.Jobs), watcher $($jx.Watched): $($jx.Said)"

        # a job may have been written: nothing writes another
        foreach ($jxCase in @(
                , @(101, '', 'exit 101 and no output')
                , @(0, 'not a line of JSON', 'exit 0 and rubbish')
                , @(0, '', 'exit 0 and nothing')
                , @(0, '{"files":[],"missed":[]}', 'exit 0 and a line with no job')
                , @(1, '', 'exit 1 with no reason, as a process ended from outside leaves')
            )) {
            Set-JxDoes $jxCase[0] $jxCase[1]
            $jx = Invoke-Jx @{ Prompt = 'go' }
            Check "$($jxCase[2]): the doubt is said, no job written here, no watcher for an empty queue" (
                $jx.Jobs -eq 0 -and $jx.Starts -eq 1 -and -not $jx.Watched -and $jx.Said.Contains($jxDoubt) -and -not $jx.Said.Contains('queued #')) "jobs $($jx.Jobs), starts $($jx.Starts), watcher $($jx.Watched): $($jx.Said)"
        }

        # a job of PowerShell's own, for the stand-in to copy as the one it wrote
        $env:CHATQ_ENGINE_JOBS = 'ps'
        $null = Invoke-Jx @{ Prompt = 'the stand-in''s job' }
        Remove-Item env:CHATQ_ENGINE_JOBS
        $jxFile = @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter '*.json')[0]
        $jxKept = Join-Path $jxDir 'kept job.json'
        Copy-Item -LiteralPath $jxFile.FullName -Destination $jxKept
        $jxTo = $jxFile.FullName
        Set-JxDoes 101 '' 0 $jxKept $jxTo
        $jx = Invoke-Jx @{ Prompt = 'go' }
        Check 'a job written and then exit 101: that one job, no second, the doubt said, the watcher asked for' ($jx.Jobs -eq 1 -and $jx.Starts -eq 1 -and $jx.Watched -eq 1 -and $jx.Said.Contains($jxDoubt)) "jobs $($jx.Jobs): $($jx.Said)"

        $jxAnswer = '{"job":' + ([System.IO.File]::ReadAllText($jxKept, $utf8) | ConvertFrom-Json | ConvertTo-Json -Compress -Depth 8) + ',"files":[],"missed":["x.png"]}'
        Set-JxDoes 0 $jxAnswer 0 $jxKept $jxTo
        $jx = Invoke-Jx @{ Prompt = 'go' }
        Check 'an answer with the job: chatq says it queued, and what was missed' ($jx.Jobs -eq 1 -and $jx.Starts -eq 1 -and $jx.Watched -eq 1 -and $jx.Said -match 'queued #\d' -and $jx.Said.Contains('could not take in x.png')) "$($jx.Said)"
        $jxArgs = $script:jxStarts[0].ArgList
        $jxReq = $script:jxStarts[0].StdIn | ConvertFrom-Json
        $jxSet = @($jxReq.set | ForEach-Object { $_[0] }) -join ','
        Check 'the exe was given the verb, the format, the whole root and the request' (
            ($jxArgs -join '|') -eq "job|create|--format|1|--root|$jxRoot" -and $jxReq.kind -eq 'prompt' -and $jxReq.prompt -eq 'go' -and
            $jxReq.row.id -eq $idCard -and $jxReq.row.titled -and $null -eq $jxReq.info.sandbox -and $null -eq $jxReq.mode -and
            $jxSet -eq 'chatWhen,typed,score,runnerUp,first,notBefore') "$($jxArgs -join '|') $($script:jxStarts[0].StdIn)"

        $script:ChatqJobExeSeconds = 2
        Set-JxDoes 0 '' 60000
        $jxClock = [Diagnostics.Stopwatch]::StartNew()
        $jx = Invoke-Jx @{ Prompt = 'go' }
        $jxTook = $jxClock.Elapsed.TotalSeconds
        Check 'past the time limit: ended, the doubt said, no job written here' (
            $jx.Jobs -eq 0 -and $jx.Starts -eq 1 -and $jx.Said.Contains($jxDoubt) -and $script:jxStarts[0].Stopped -eq 'timeout' -and $jxTook -lt 40 -and
            -not (Get-Process -Id $script:jxStarts[0].Pid -EA SilentlyContinue)) "jobs $($jx.Jobs), $jxTook s: $($jx.Said)"
        # a request past what the pipe holds, to an exe that does not read it
        Set-JxDoes 0 '' 60000 -How 'deaf'
        $jxClock = [Diagnostics.Stopwatch]::StartNew()
        $jx = Invoke-Jx @{ Prompt = 'x' * 200000 }
        $jxTook = $jxClock.Elapsed.TotalSeconds
        Check 'an exe that does not read its stdin: ended at the time limit too, the doubt said' (
            $jx.Jobs -eq 0 -and $jx.Starts -eq 1 -and $jx.Said.Contains($jxDoubt) -and $script:jxStarts[0].Stopped -eq 'timeout' -and $jxTook -lt 40 -and
            -not (Get-Process -Id $script:jxStarts[0].Pid -EA SilentlyContinue)) "jobs $($jx.Jobs), $jxTook s, stopped $($script:jxStarts[0].Stopped): $($jx.Said)"
        $script:ChatqJobExeSeconds = $jxWas.ChatqJobExeSeconds

        # --- the editor's two calls ------------------------------------------------
        $script:jxText = 'from the tab'
        Set-JxDoes 2 '{"step":"both of them"}'
        $jx = Invoke-Jx @{}
        Check 'editor, exit 2 from both: PowerShell takes the slot and registers, one job' (
            $jx.Jobs -eq 1 -and (Get-JxVerbs) -eq 'slot,register' -and $jx.Said -match 'queued #') "jobs $($jx.Jobs), $(Get-JxVerbs): $($jx.Said)"

        # the stand-in reads none of its stdin's fields: what chatq put there
        $jxAsk = $script:jxStarts[0].StdIn | ConvertFrom-Json
        $jxReg = $script:jxStarts[1].StdIn | ConvertFrom-Json
        $jxJob = Read-ChatqJson (Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter '*.json')[0].FullName
        Check 'editor, what the slot and register calls were given' (
            $jxAsk.kind -eq 'prompt' -and $jxAsk.row.provider -eq 'claude' -and $jxAsk.row.id -eq $idCard -and $jxAsk.row.title -and $jxAsk.title -eq '' -and
            $jxReg.kind -eq 'prompt' -and $jxReg.prompt -eq '' -and $jxReg.row.id -eq $idCard -and $jxReg.info.cwd -and
            $jxReg.slot.seq -eq $jxJob.seq -and $jxReg.slot.id -eq $jxJob.id -and $jxReg.slot.file -eq $jxJob.promptFile) "$($script:jxStarts[0].StdIn)`n$($script:jxStarts[1].StdIn)"

        # the tab's text picks another chat: the register names that one, and
        # the prompt file by its new name
        $jxResolve = ${function:Resolve-ChatqTarget}
        ${function:Resolve-ChatqTarget} = {
            param([string]$Target, [string]$Prompt, [string]$Provider, [switch]$AllProjects)
            $r = & $jxResolve $(if ($Prompt) { $idFw } else { $idCard }) '' $Provider -AllProjects
            $r.Rule = 'title/relevance'
            $r
        }
        try { $jx = Invoke-Jx @{} } finally { ${function:Resolve-ChatqTarget} = $jxResolve }
        $jxReg = $script:jxStarts[1].StdIn | ConvertFrom-Json
        Check 'editor, a re-pick: the register has the new chat and the new file name' (
            $jx.Jobs -eq 1 -and $jx.Said.Contains('re-picked') -and $jxReg.row.id -eq $idFw -and $jxReg.slot.file -like '*Parser rewrite*' -and
            (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir $jxReg.slot.file))) "$($script:jxStarts[1].StdIn)`n$($jx.Said)"

        # a process still there past its time limit may write yet: nothing
        # registers the job a second time. The slot has the short limit
        $jxSpy = ${function:Invoke-ChatqProcess}
        $script:jxLimits = [System.Collections.Generic.List[string]]::new()
        ${function:Invoke-ChatqProcess} = {
            param([string]$Exe, [string[]]$ArgList, [string]$StdIn, [int]$TimeoutSec, [switch]$TimedStdIn, [scriptblock]$OnLine, [scriptblock]$OnSpawn,
                [string]$WorkDir, [hashtable]$SetEnv, [string]$LogPath, [scriptblock]$OnTick)
            if ($ArgList[0] -ne 'job') { return & $jxRun @PSBoundParameters }
            $script:jxLimits.Add("$($ArgList[1]) $TimeoutSec")
            if ($ArgList[1] -eq 'slot') { return [pscustomobject]@{ ExitCode = 2; Stopped = $null } }
            & $OnSpawn ([pscustomobject]@{ HasExited = $false })
            [pscustomobject]@{ ExitCode = $null; Stopped = 'timeout' }
        }
        try { $jx = Invoke-Jx @{} } finally { ${function:Invoke-ChatqProcess} = $jxSpy }
        Check 'editor, register in doubt and the exe still running: no job written here, the doubt said' (
            $jx.Jobs -eq 0 -and $jx.Said.Contains($jxDoubt)) "jobs $($jx.Jobs): $($jx.Said)"
        Check 'the slot is given 30 s, the register 600' (($script:jxLimits -join ',') -eq 'slot 30,register 600') ($script:jxLimits -join ',')

        # the tab gives the register its own answer
        $script:jxInTab = { Set-JxDoes 2 '{"step":"x"}' }
        Set-JxDoes 101 ''
        $jx = Invoke-Jx @{}
        Check 'editor, slot in doubt: PowerShell takes one, one job at the end' (
            $jx.Jobs -eq 1 -and (Get-JxVerbs) -eq 'slot,register' -and -not $jx.Said.Contains($jxDoubt)) "jobs $($jx.Jobs), $(Get-JxVerbs): $($jx.Said)"

        $script:jxInTab = $null
        Set-JxDoes 1 '{"error":"no slot, the stand-in says"}'
        $jx = Invoke-Jx @{}
        Check 'editor, slot refused: its words, no tab, nothing left' (
            $jx.Jobs -eq 0 -and (Get-JxVerbs) -eq 'slot' -and $jx.Said.Contains('  no slot, the stand-in says') -and -not $jx.Said.Contains('editor tab') -and
            -not @(Get-JxQueueNames)) "jobs $($jx.Jobs), $(Get-JxVerbs): $($jx.Said)"

        # a slot of the stand-in's own: the prompt file it copies, and its line
        $jxHeader = Join-Path $jxDir 'slot header.md'
        [System.IO.File]::WriteAllText($jxHeader, '', $utf8)
        $jxSlotFile = Join-Path $script:ChatqQueueDir '#9 slot.md'
        $script:jxInTab = { param($Path) $script:jxTab = $Path; Set-JxDoes 2 '{"step":"x"}' }
        Set-JxDoes 0 '{"seq":9,"id":"20260101-000000-abcd","file":"#9 slot.md","header":""}' 0 $jxHeader $jxSlotFile
        $jx = Invoke-Jx @{}
        Check 'editor, the slot the exe answers is the one used' (
            $jx.Jobs -eq 1 -and $script:jxTab -eq $jxSlotFile -and $jx.Said.Contains('queued #9') -and
            (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir '20260101-000000-abcd.json'))) "tab $($script:jxTab): $($jx.Said)"

        $script:jxInTab = { Set-JxDoes 101 '' }
        Set-JxDoes 2 '{"step":"x"}'
        $jx = Invoke-Jx @{}
        Check 'editor, register in doubt with no job there: PowerShell registers it, once, and nothing is said of a doubt' (
            $jx.Jobs -eq 1 -and (Get-JxVerbs) -eq 'slot,register' -and $jx.Said -match 'queued #' -and -not $jx.Said.Contains($jxDoubt)) "jobs $($jx.Jobs): $($jx.Said)"

        # the job written and then a doubt: <id>.json is there, and is the job
        $script:jxInTab = {
            $id = @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Directory)[0].Name
            $kept = Join-Path $jxDir 'registered.json'
            $job = [System.IO.File]::ReadAllText($jxKept, $utf8) | ConvertFrom-Json
            $job.id = $id
            $job.seq = 77
            [System.IO.File]::WriteAllText($kept, ($job | ConvertTo-Json -Depth 8), $utf8)
            Set-JxDoes 101 '' 0 $kept (Join-Path $script:ChatqQueueDir "$id.json")
        }
        Set-JxDoes 2 '{"step":"x"}'
        $jx = Invoke-Jx @{}
        Check 'editor, register in doubt with the job there: it is read, not written again' (
            $jx.Jobs -eq 1 -and $jx.Said.Contains('queued #77') -and -not $jx.Said.Contains($jxDoubt)) "jobs $($jx.Jobs): $($jx.Said)"

        $script:jxInTab = { Set-JxDoes 1 '{"error":"no job, the stand-in says"}' }
        Set-JxDoes 2 '{"step":"x"}'
        $jx = Invoke-Jx @{}
        Check 'editor, register refused: its words, no job, the prompt kept' (
            $jx.Jobs -eq 0 -and $jx.Said.Contains('  no job, the stand-in says') -and -not $jx.Watched -and
            @(Get-JxQueueNames | Where-Object { $_ -like '*.md' }).Count -eq 1) "jobs $($jx.Jobs): $($jx.Said)"

        $script:jxInTab = $null
        $script:jxText = ''
        Set-JxDoes 2 '{"step":"x"}'
        $jx = Invoke-Jx @{}
        Check 'editor cancelled: no job, no file, no folder, no register' (
            $jx.Jobs -eq 0 -and (Get-JxVerbs) -eq 'slot' -and $jx.Said.Contains('cancelled') -and -not @(Get-JxQueueNames)) "$(Get-JxVerbs): $(@(Get-JxQueueNames) -join ',')"
        $script:jxText = 'from the tab'
        $script:ChatqClipboardSeam = { [pscustomobject]@{ Image = [byte[]](0x89, 0x50, 0x4E, 0x47, 9, 9); Files = @(); Text = $null } }
        try { Test-Jx 'editor, a pasted image: PowerShell for both' (Invoke-Jx @{ Paste = $true }) 1 0 }
        finally { $script:ChatqClipboardSeam = $null }
        Test-Jx 'editor, a new Copilot CLI chat: PowerShell for both' (Invoke-Jx @{ New = $jxProj; Provider = 'copilotcli' } 'a title') 1 0
        $script:jxText = ''
    }

    # --- the real exe against PowerShell's writer ---------------------------------
    if (-not $suiteChatqd) {
        Write-Host '  skip  job-exe: no -Chatqd <chatqd.exe>, so the real exe''s job is not compared with PowerShell''s' -ForegroundColor Yellow
    }
    else {
        $env:CHATQ_CHATQD = $suiteChatqd
        $script:ChatqJobExeRefused = $null

        # a chat with no title record, no sandbox and no model known, in a folder
        # with Hangul and a space; and one renamed by hand
        function New-JxChat([string]$Id, [string]$Custom) {
            $dir = Join-Path (Join-Path $claudeHome 'projects') (Get-Slug $jxProj)
            $null = New-Item -ItemType Directory -Path $dir -Force
            $path = Join-Path $dir "$Id.jsonl"
            $at = (Get-Date).ToUniversalTime().AddHours(-2).ToString('o')
            $lines = @(([ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = (U '\uCCAB \uC9C8\uBB38 of a plain chat') }
                        uuid = [guid]::NewGuid().ToString(); timestamp = $at; cwd = $jxProj; sessionId = $Id } | ConvertTo-Json -Compress -Depth 6))
            if ($Custom) { $lines += ([ordered]@{ type = 'custom-title'; customTitle = $Custom; sessionId = $Id } | ConvertTo-Json -Compress) }
            [System.IO.File]::WriteAllText($path, ($lines -join "`n") + "`n", $utf8)
            $jxMade.Add($path)
        }
        $jxPlain = 'abababab-0000-4000-8000-000000000001'
        $jxNamed = 'cdcdcdcd-0000-4000-8000-000000000002'
        New-JxChat $jxPlain
        New-JxChat $jxNamed 'named by hand'
        foreach ($id in $jxPlain, $jxNamed, $idCard) { Set-ChatqHeldTitleMark $id 'phone chat' }

        # what one chatq left: the record with what differs by the second
        # blanked, the prompt file's bytes, the files and the jobs.log line
        function Get-JxLeft([hashtable]$A, [string]$Target) {
            $log = Join-Path $script:ChatqLogDir 'jobs.log'
            Remove-Item -LiteralPath $log -Force -EA SilentlyContinue
            $got = Invoke-Jx $A $Target
            $left = [pscustomobject]@{ Jobs = $got.Jobs; Starts = $got.Starts; Said = $got.Said; Record = ''; Prompt = ''; Files = ''; Log = '' }
            if ($got.Jobs -ne 1) { return $left }
            $job = [System.IO.File]::ReadAllText(@(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter '*.json')[0].FullName, $utf8) | ConvertFrom-Json
            $left.Prompt = [Convert]::ToBase64String([System.IO.File]::ReadAllBytes((Join-Path $script:ChatqQueueDir $job.promptFile)))
            $left.Files = @(Get-ChatqAttachments $job | ForEach-Object { "$($_.Name):$($_.Length)" }) -join ','
            $left.Log = ([System.IO.File]::ReadAllText($log, $utf8).Trim() -replace '^[^#]*', '')
            $job.id = $job.createdAt = 'masked'
            # a new chat's session id is chosen at each call, and names its file
            if ($job.kind -eq 'new') { $job.path = $job.path.Replace($job.sessionId, 'masked'); $job.sessionId = 'masked' }
            if ($job.first) { $job.first = 'masked' }
            foreach ($h in $job.history) { $h.at = 'masked' }
            $left.Record = $job | ConvertTo-Json -Depth 8
            $left
        }
        $jxAtt = Join-Path $jxProj (U 'note \uD55C\uAE00.txt')
        [System.IO.File]::WriteAllText($jxAtt, 'a note', $utf8)
        $jxCardTarget = $idCard.Substring(0, 8)
        $jxBig = ((U '\uAE34 \uD504\uB86C\uD504\uD2B8 "quoted" <a> & \\ ') * 2000)
        foreach ($jxCase in @(
                , @('a prompt, Hangul and quotes in it', @{ Prompt = (U '\uD55C\uAE00 "\uB530\uC634\uD45C" <b> & ''x''') }, $jxCardTarget)
                , @('a chat found by words, with -First, -Model and -Mode', @{ Prompt = 'go'; First = $true; Model = 'sonnet'; Mode = 'plan' }, 'card redesign')
                , @('-Continue', @{ Continue = $true }, $jxCardTarget)
                , @('-Every', @{ Prompt = 'again'; Every = 'daily 09:00' }, $jxCardTarget)
                , @('a file', @{ Prompt = 'read it'; Attach = $jxAtt }, $jxCardTarget)
                , @('a linked file', @{ Prompt = "see [the note]($($jxAtt -replace ' ', '%20'))" }, $jxCardTarget)
                , @('a prompt over 32K', @{ Prompt = $jxBig }, $jxCardTarget)
                , @('a Codex chat', @{ Prompt = 'go' }, $cxId)
                , @('a chat with no title record, no sandbox and no model, a mark held for it', @{ Prompt = 'go' }, $jxPlain)
                , @('a chat renamed by hand, a mark held for it', @{ Prompt = 'go' }, $jxNamed)
                , @('-New, named', @{ New = $jxProj; Prompt = 'build it'; Mode = 'plan'; Model = 'sonnet' }, (U '\uC0C8 chat'))
                , @('-New, named by its first line, with a file', @{ New = $jxProj; Prompt = (U '\uCCAB \uC904\nand more'); Attach = $jxAtt; First = $true }, '')
            )) {
            $env:CHATQ_ENGINE_JOBS = 'ps'
            $jxPs = Get-JxLeft $jxCase[1] $jxCase[2]
            Remove-Item env:CHATQ_ENGINE_JOBS
            $jxRs = Get-JxLeft $jxCase[1] $jxCase[2]
            $jxDiff = @('Record', 'Prompt', 'Files', 'Log' | Where-Object { $jxPs.$_ -cne $jxRs.$_ })
            Check "the exe's job is PowerShell's: $($jxCase[0])" (
                $jxPs.Jobs -eq 1 -and $jxRs.Jobs -eq 1 -and $jxPs.Starts -eq 0 -and $jxRs.Starts -eq 1 -and $script:jxStarts[0].Code -eq 0 -and -not $jxDiff) `
                "differ: $($jxDiff -join ','); jobs $($jxPs.Jobs)/$($jxRs.Jobs), starts $($jxRs.Starts)`n$($jxPs.Record)`n-- against --`n$($jxRs.Record)`n$($jxPs.Log) / $($jxRs.Log)`n$($jxRs.Said)"
            if ($jxCase[2] -eq $jxPlain) {
                Check '  its title is the held one, and its model and sandbox stay null' (
                    $jxRs.Record -match '"title":\s+"phone chat"' -and $jxRs.Record -match '"model":\s+null' -and $jxRs.Record -match '"sandbox":\s+null' -and $jxRs.Record -match '"titleHeld":\s+true') $jxRs.Record
            }
            if ($jxCase[2] -eq $jxNamed) {
                Check '  its own name stays, whatever mark is held' ($jxRs.Record -match '"title":\s+"named by hand"' -and $jxRs.Record -notmatch 'titleHeld') $jxRs.Record
            }
        }
        # both editor paths, the same way: the tab writes $jxText
        $jxRepo = Join-Path $jxDir 'repo'
        $null = New-Item -ItemType Directory -Path $jxRepo -Force
        $jxGit = [bool](Get-Command git -EA SilentlyContinue)
        if ($jxGit) {
            $null = & git -C $jxRepo init -q 2>&1
            $null = & git -C $jxRepo -c user.name=t -c user.email=t@example.invalid commit -q --allow-empty -m first 2>&1
        }
        $jxTabs = @(
            , @('a prompt', @{}, $jxCardTarget, (U '\uD55C\uAE00 "from" the <tab> &'))
            , @('-Every and -WhenSpare', @{ Every = 'daily 09:00'; WhenSpare = $true }, $jxCardTarget, 'again')
            , @('a file and -First', @{ Attach = $jxAtt; First = $true }, $jxCardTarget, 'read it')
            , @('a linked file', @{}, $jxCardTarget, "see [the note]($($jxAtt -replace ' ', '%20'))")
            , @('a chat with no title record, a mark held for it and no neutral title', @{}, $jxPlain, 'go')
            , @('-New, named, -Mode and -WhenSpare', @{ New = $jxProj; Mode = 'plan'; WhenSpare = $true }, (U '\uC0C8 chat'), 'build it')
            , @('-New, named by its first line', @{ New = $jxProj }, '', (U '\uCCAB \uC904\nand more'))
        )
        if ($jxGit) { $jxTabs += , @('-New in a worktree', @{ New = $jxRepo; Worktree = $true }, 'in a worktree', 'build it') }
        foreach ($jxCase in $jxTabs) {
            $script:jxText = $jxCase[3]
            $env:CHATQ_ENGINE_JOBS = 'ps'
            $jxPs = Get-JxLeft $jxCase[1] $jxCase[2]
            Remove-Item env:CHATQ_ENGINE_JOBS
            $jxRs = Get-JxLeft $jxCase[1] $jxCase[2]
            $jxCodes = @($script:jxStarts | ForEach-Object Code) -join ','
            $jxDiff = @('Record', 'Prompt', 'Files', 'Log' | Where-Object { $jxPs.$_ -cne $jxRs.$_ })
            Check "the exe's editor job is PowerShell's: $($jxCase[0])" (
                $jxPs.Jobs -eq 1 -and $jxRs.Jobs -eq 1 -and $jxPs.Starts -eq 0 -and (Get-JxVerbs) -eq 'slot,register' -and $jxCodes -eq '0,0' -and -not $jxDiff) `
                "differ: $($jxDiff -join ','); jobs $($jxPs.Jobs)/$($jxRs.Jobs), $(Get-JxVerbs) exit $jxCodes`n$($jxPs.Record)`n-- against --`n$($jxRs.Record)`n$($jxPs.Log) / $($jxRs.Log)`n$($jxRs.Said)"
        }
        $script:jxText = ''
        $jx = Invoke-Jx @{}
        Check 'the exe''s slot, the editor cancelled: no job, no file, no folder' ($jx.Jobs -eq 0 -and (Get-JxVerbs) -eq 'slot' -and -not @(Get-JxQueueNames)) "$(Get-JxVerbs): $(@(Get-JxQueueNames) -join ',')"
        # held open by another, it passes chatq's look and cannot be copied
        $jxHeld = [System.IO.File]::Open($jxAtt, 'Open', 'Read', 'None')
        try { $jx = Invoke-Jx @{ Prompt = 'go'; Attach = $jxAtt } } finally { $jxHeld.Dispose() }
        Check 'a refusal of the exe''s is said as PowerShell says it, with no job' ($jx.Jobs -eq 0 -and $jx.Starts -eq 1 -and $script:jxStarts[0].Code -eq 1 -and
            -not $jx.Watched -and $jx.Said.Contains('  a file could not be copied - nothing queued: ')) "exit $(@($script:jxStarts | ForEach-Object Code) -join ','): $($jx.Said)"
    }
}
finally {
    ${function:Invoke-ChatqProcess} = $jxRun
    ${function:Start-ChatqWatcher} = $jxWatch
    ${function:Invoke-ChatqEditor} = $jxEditor
    foreach ($n in $jxWas.Keys) { Set-Variable -Name $n -Value $jxWas[$n] -Scope Script }
    $env:CHATQ_CHATQD = $jxEnv.Chatqd
    $env:CHATQ_ENGINE_JOBS = $jxEnv.Engine
    $script:ChatqJobExeRefused = $null
    foreach ($f in $jxMade) { Remove-Item -LiteralPath $f -Force -EA SilentlyContinue }
}
