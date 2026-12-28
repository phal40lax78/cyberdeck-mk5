# tests/sections/pair-exe.ps1: dot-sourced by tests/run-tests.ps1 in its
# turn, never on its own - it uses what the runner and the sections before it
# set, New-PhPairMessage and $phFeedOf of section phone among them.

# --- pairing: PowerShell's and chatqd's (`pair`) -------------------------------
# The runner holds CHATQ_ENGINE_PAIR=ps; here alone it is lifted. PowerShell's
# sends land in the Join seam, the exe's in its capture seam: nothing reaches
# Join, ntfy or a phone.
Section 'pairing in chatqd.exe'

# a data folder of this section's own, with Hangul and spaces in the root the
# exe is handed
$pxDir = Join-Path $sb (U 'pair exe \uD55C\uAE00 home')
$pxRoot = Join-Path $pxDir 'tool root'
$pxCap = Join-Path $pxDir 'capture'
$pxHome = Join-Path $pxDir 'no chats'
$null = New-Item -ItemType Directory -Path (Join-Path $pxRoot 'data'), $pxCap, $pxHome -Force

# every path under the data folder moves to this section's
$pxWas = @{ ChatRoot = $script:ChatRoot }
foreach ($v in @(Get-Variable -Scope Script -Name 'Chatq*')) {
    if ($v.Value -is [string] -and $v.Value.StartsWith($script:ChatqData, [StringComparison]::OrdinalIgnoreCase)) { $pxWas[$v.Name] = $v.Value }
}
foreach ($n in 'ChatqSpawn', 'ChatqJoinSeam', 'ChatqReplyPollSeam', 'ChatqAskSeam', 'ChatqPairWaitSeam', 'ChatqIdleSeam', 'ChatqForeground', 'ChatqPairExeSeconds', 'ChatqReplyJunkLog') {
    $pxWas[$n] = Get-Variable -Name $n -Scope Script -ValueOnly
}
$pxEnv = @{}
foreach ($n in 'CHATQ_CHATQD', 'CHATQ_ENGINE_PAIR', 'CHATQ_NATIVE_SEAMS', 'CLAUDE_CONFIG_DIR', 'CODEX_HOME', 'CHATQ_WATCHER') {
    $pxEnv[$n] = [Environment]::GetEnvironmentVariable($n)
}
$pxRun = ${function:Invoke-ChatqProcess}
$script:pxStarts = [System.Collections.Generic.List[object]]::new()
$script:PxJoins = [System.Collections.Generic.List[string]]::new()
$pxKey = '0123456789abcdef0123456789abcdef'
$pxLost = 'chatq''s program ended without an answer - a phone paired before may be cut off. Pair again (chatnotify -Pair)'

function Get-PxCfgText { [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8) }
function Set-PxCfgText([string]$Text) { [System.IO.File]::WriteAllText($script:ChatqConfigPath, $Text, $utf8) }
# a fresh data folder: Join set up, no phone, no pairing
function Reset-Px {
    foreach ($p in $script:ChatqConfigPath, $script:ChatqReplyPath) { Remove-Item -LiteralPath $p -Force -EA SilentlyContinue }
    Remove-Item -Path (Join-Path $pxCap '*') -Force -EA SilentlyContinue
    Save-ChatqConfig ([pscustomobject]@{ join = [pscustomobject]@{ apiKey = [pscustomobject](Protect-ChatqSecret $pxKey); device = 'group.phone' } })
    $script:pxStarts.Clear()
    $script:PxJoins.Clear()
}
# the phone's answer to the pairing whose push had this URL, taken by
# PowerShell's poll; the candidate it left
function Send-PxAnswer([string]$Url, [string]$Name = 'Pixel') {
    $f = (Get-JoinPush $Url).F
    $script:PxFeed = & $phFeedOf @(, @("px$([guid]::NewGuid().ToString('N'))", (New-PhPairMessage $f (New-ChatqRandomBytes 32) $Name)))
    $null = Invoke-ChatqReplyPoll -Force
    @(Get-ChatqPairCandidates)[-1]
}
function Get-PxPairId { $c = Get-ChatqConfig; if ($c.reply -and $c.reply.pairing) { [string]$c.reply.pairing.id } else { '' } }

try {
    $pxOld = $script:ChatqData
    $script:ChatRoot = $pxRoot
    foreach ($n in @($pxWas.Keys)) {
        if ($n -ne 'ChatRoot' -and $pxWas[$n] -is [string] -and $pxWas[$n].StartsWith($pxOld, [StringComparison]::OrdinalIgnoreCase)) {
            Set-Variable -Scope Script -Name $n -Value ((Join-Path $pxRoot 'data') + $pxWas[$n].Substring($pxOld.Length))
        }
    }
    $script:ChatqSpawn = { $true }
    $script:ChatqJoinSeam = { param($u) $script:PxJoins.Add($u); $null }
    $script:PxFeed = ''
    $script:ChatqReplyPollSeam = { param($u) $script:PxFeed }
    $script:ChatqAskSeam = $false
    $script:ChatqPairWaitSeam = $null
    $script:ChatqIdleSeam = 99999
    $script:ChatqForeground = $false
    $script:ChatqReplyJunkLog = @{}
    $script:ChatqPairExeRefused = $null
    $env:CHATQ_WATCHER = '1'
    $env:CLAUDE_CONFIG_DIR = $pxHome
    $env:CODEX_HOME = $pxHome
    Remove-Item env:CHATQ_ENGINE_PAIR -EA SilentlyContinue
    # the exe's own seams, set before any exe is started
    $pxSeams = Join-Path $pxDir 'seams.json'
    [System.IO.File]::WriteAllText($pxSeams, ([ordered]@{ spawn = $true; capture = $pxCap; alive = $true; idleSeconds = 99999 } | ConvertTo-Json), $utf8)
    $env:CHATQ_NATIVE_SEAMS = $pxSeams

    function Invoke-ChatqProcess {
        param([string]$Exe, [string[]]$ArgList, [string]$StdIn, [int]$TimeoutSec, [switch]$TimedStdIn, [scriptblock]$OnLine, [scriptblock]$OnSpawn,
            [string]$WorkDir, [hashtable]$SetEnv, [string]$LogPath, [scriptblock]$OnTick)
        $pxR = & $pxRun @PSBoundParameters
        if ($ArgList[0] -eq 'pair') { $script:pxStarts.Add([pscustomobject]@{ ArgList = $ArgList; StdIn = $StdIn; Code = $pxR.ExitCode; Stopped = $pxR.Stopped; Pid = $pxR.Pid }) }
        $pxR
    }

    # --- with no exe started ------------------------------------------------------
    Reset-Px
    $env:CHATQ_CHATQD = Join-Path $pxDir 'no such exe.exe'
    $px = Start-ChatqPairing
    Check 'no exe: PowerShell pairs, one push' (-not $px.Error -and $px.Sent -and $script:PxJoins.Count -eq 1 -and -not $script:pxStarts.Count -and (Get-PxPairId)) "$($px.Error), starts $($script:pxStarts.Count)"

    # --- a stand-in exe -----------------------------------------------------------
    # it reads its stdin, sleeps, copies a file where it is told, says a line
    # and exits, all as does.txt beside it has it
    $pxCsc = Join-Path $env:windir 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    $pxFake = Join-Path $pxDir 'stand-in.exe'
    if (Test-Path -LiteralPath $pxCsc) {
        $pxSrc = Join-Path $pxDir 'stand-in.cs'
        [System.IO.File]::WriteAllText($pxSrc, @'
using System;
using System.IO;
using System.Text;
static class StandIn {
    static int Main(string[] a) {
        var utf8 = new UTF8Encoding(false);
        var does = File.ReadAllLines(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "does.txt"), utf8);
        using (var i = Console.OpenStandardInput()) i.CopyTo(Stream.Null);
        System.Threading.Thread.Sleep(int.Parse(does[0]));
        if (does[3].Length > 0) File.Copy(does[3], does[4], true);
        var line = utf8.GetBytes(does[2] + "\n");
        using (var o = Console.OpenStandardOutput()) o.Write(line, 0, line.Length);
        return int.Parse(does[1]);
    }
}
'@, $utf8)
        $null = & $pxCsc /nologo /target:winexe "/out:$pxFake" $pxSrc 2>&1
    }
    if (-not (Test-Path -LiteralPath $pxFake)) {
        Write-Host "  skip  pair-exe: no csc.exe at $pxCsc to build the stand-in exe (exit codes, a doubt, a hang, CHATQ_ENGINE_PAIR=ps)" -ForegroundColor Yellow
    }
    else {
        function Set-PxDoes([int]$Exit, [string]$Line, [int]$SleepMs = 0, [string]$From = '', [string]$To = '') {
            [System.IO.File]::WriteAllText((Join-Path $pxDir 'does.txt'), "$SleepMs`n$Exit`n$Line`n$From`n$To`n", $utf8)
        }
        $env:CHATQ_CHATQD = $pxFake
        $pxKept = Join-Path $pxDir 'kept config.json'

        Reset-Px
        Set-PxDoes 101 ''
        $env:CHATQ_ENGINE_PAIR = 'ps'
        $px = Start-ChatqPairing
        Remove-Item env:CHATQ_ENGINE_PAIR
        Check 'CHATQ_ENGINE_PAIR=ps: PowerShell pairs, the exe is not started' (-not $px.Error -and $script:PxJoins.Count -eq 1 -and -not $script:pxStarts.Count) "$($px.Error), starts $($script:pxStarts.Count)"
        $pxPath = $script:ChatqConfigPath
        $script:ChatqConfigPath = Join-Path $pxDir 'config elsewhere.json'
        $pxElse = Get-ChatqPairExe
        $script:ChatqConfigPath = $pxPath
        Check 'a config.json that is not the root''s: no exe for it' (-not $pxElse -and (Get-ChatqPairExe) -eq $pxFake) "$pxElse | $(Get-ChatqPairExe)"

        # nothing was written: PowerShell does it
        Reset-Px
        Set-PxDoes 2 ''
        $px = Start-ChatqPairing
        $px2 = Start-ChatqPairing
        Check 'exit 2: PowerShell pairs, and the exe is started again next time' (
            -not $px.Error -and -not $px2.Error -and $script:PxJoins.Count -eq 2 -and $script:pxStarts.Count -eq 2) "$($px.Error) $($px2.Error), starts $($script:pxStarts.Count)"
        foreach ($pxCode in 3, 64) {
            Reset-Px
            $script:ChatqPairExeRefused = $null
            Set-PxDoes $pxCode ''
            $px = Start-ChatqPairing
            $px2 = Start-ChatqPairing
            Check "exit ${pxCode}: PowerShell pairs, and the exe is not started again" (
                -not $px.Error -and -not $px2.Error -and $script:PxJoins.Count -eq 2 -and $script:pxStarts.Count -eq 1) "$($px.Error) $($px2.Error), starts $($script:pxStarts.Count)"
        }
        $script:ChatqPairExeRefused = $null

        # it may have acted: never a second start, never a second push
        foreach ($pxCase in @(
                , @(101, '', 'exit 101 and no output')
                , @(0, 'not a line of JSON', 'exit 0 and rubbish')
                , @(0, '', 'exit 0 and nothing')
                , @(1, '', 'exit 1 with no line')
                , @(1, '{"ok":true}', 'exit 1 and a line that says done')
            )) {
            foreach ($pxQr in $false, $true) {
                Reset-Px
                Set-PxDoes $pxCase[0] $pxCase[1]
                $px = Start-ChatqPairing -Qr:$pxQr
                Check "start$(if ($pxQr) { ' by QR' }), $($pxCase[2]): the doubt, one start, no push and no pairing of PowerShell's" (
                    $px.Error -ceq $pxLost -and $px.Code -eq 'doubt' -and $script:pxStarts.Count -eq 1 -and -not $script:PxJoins.Count -and -not (Get-PxPairId)) "$($px.Error), starts $($script:pxStarts.Count), pushes $($script:PxJoins.Count)"
            }
        }
        Reset-Px
        Set-PxDoes 101 ''
        $pxSaid = (chatnotify -Pair 6>&1 | Out-String -Width 4000)
        Check 'chatnotify -Pair says the doubt, and does not wait for a phone' ($pxSaid.Contains("  pairing: $pxLost") -and $pxSaid -notlike '*pairing alert sent*' -and $script:pxStarts.Count -eq 1) $pxSaid

        Reset-Px
        $script:ChatqPairExeSeconds = 2
        Set-PxDoes 0 '' 60000
        $pxClock = [Diagnostics.Stopwatch]::StartNew()
        $px = Start-ChatqPairing
        $pxTook = $pxClock.Elapsed.TotalSeconds
        $script:ChatqPairExeSeconds = $pxWas.ChatqPairExeSeconds
        Check 'past the time limit: ended, the doubt, no push' ($px.Code -eq 'doubt' -and $script:pxStarts[0].Stopped -eq 'timeout' -and $pxTook -lt 40 -and
            -not (Get-Process -Id $script:pxStarts[0].Pid -EA SilentlyContinue) -and -not $script:PxJoins.Count) "$pxTook s, $($px.Error)"

        # what it answers is what the caller gets
        Reset-Px
        Set-PxDoes 1 '{"ok":false,"code":"not-sent","error":"the stand-in could not send","lines":["join: HTTP 500"]}'
        $px = Start-ChatqPairing
        Check 'a refusal: its words, code and lines, and nothing done here' ($px.Error -eq 'the stand-in could not send' -and $px.Code -eq 'not-sent' -and
            @($script:ChatqAlertReport) -join '|' -eq 'join: HTTP 500' -and -not $script:PxJoins.Count -and -not (Get-PxPairId)) "$($px.Error) / $($script:ChatqAlertReport -join '|')"
        Set-PxDoes 0 '{"ok":true,"code":null,"lines":[],"sent":false,"until":"2030-01-02T03:04:05+00:00","qr":{"version":1,"size":3,"rows":["101","010","111"]},"watcher":"data/logs/watcher.log may say why"}'
        $pxOut = @(Start-ChatqPairing -Qr 6>&1)
        $px = $pxOut[-1]
        Check 'a QR answer: the rows as modules, the time as a date, the watcher line as PowerShell says it' ($px.Shown -and -not $px.Sent -and $px.Qr.Size -eq 3 -and
            ($px.Qr.Modules -join '') -eq '101010111' -and $px.Until -is [datetime] -and $px.Until.ToUniversalTime().Year -eq 2030 -and
            "$($pxOut[0])" -eq '  cannot start the watcher: data/logs/watcher.log may say why') "$($pxOut | Out-String)"
        $pxReq = $script:pxStarts[-1].StdIn | ConvertFrom-Json
        $pxLaunch = (Get-ChatqWatcherLaunch -Native $pxFake).Args
        $pxCulture = $pxLaunch[[array]::IndexOf($pxLaunch, '--culture') + 1]
        $pxEd = if ($PSVersionTable.PSEdition -eq 'Core') { 'core' } else { 'desktop' }
        Check 'the exe was given the verb, the format, the whole root and the request' (
            ($script:pxStarts[-1].ArgList -join '|') -eq "pair|qr|--format|1|--root|$pxRoot|--culture|$pxCulture" -and $pxReq.ps -eq $pxEd -and $pxReq.from -eq 'shell' -and
            $null -eq $pxReq.id -and $null -eq $pxReq.code) "$($script:pxStarts[-1].ArgList -join '|') $($script:pxStarts[-1].StdIn)"

        # --- a doubt at confirm -------------------------------------------------
        # paired long ago, no pairing open: not a phone paired just now
        Reset-Px
        $env:CHATQ_ENGINE_PAIR = 'ps'
        $null = Start-ChatqPairing
        $pc = Send-PxAnswer $script:PxJoins[0]
        $pxOpen = Get-PxCfgText
        $pxReplies = [System.IO.File]::ReadAllText($script:ChatqReplyPath, $utf8)
        $cr = Confirm-ChatqPairing -Id $pc.Id
        $pxPaired = Get-PxCfgText
        Remove-Item env:CHATQ_ENGINE_PAIR
        Set-PxDoes 101 ''
        $script:PxJoins.Clear()
        $cr = Confirm-ChatqPairing -Code $pc.Code
        Check 'confirm in doubt on a PC paired before, no pairing open: not called paired' ($cr.Error -like '*no pairing is waiting*' -and -not $cr.Label -and -not $script:PxJoins.Count) "$($cr.Error) $($cr.Label)"

        # the exe saved config.json and died
        Set-PxCfgText $pxOpen
        [System.IO.File]::WriteAllText($script:ChatqReplyPath, $pxReplies, $utf8)
        [System.IO.File]::WriteAllText($pxKept, $pxPaired, $utf8)
        Set-PxDoes 101 '' 0 $pxKept $script:ChatqConfigPath
        $script:pxStarts.Clear()
        $script:PxJoins.Clear()
        $cr = Confirm-ChatqPairing -Id $pc.Id
        Check 'confirm in doubt after the save: paired, and the paired alert sent from here' (-not $cr.Error -and $cr.Label -eq 'Pixel' -and $cr.Sent -and
            $script:pxStarts.Count -eq 1 -and $script:PxJoins.Count -eq 1 -and (Get-JoinPush $script:PxJoins[0]).Q['text'] -like 'paired - Pixel.*') "$($cr.Error) $($cr.Label), pushes $($script:PxJoins.Count)"

        # the exe did nothing: PowerShell confirms
        Set-PxCfgText $pxOpen
        [System.IO.File]::WriteAllText($script:ChatqReplyPath, $pxReplies, $utf8)
        Set-PxDoes 101 ''
        $script:pxStarts.Clear()
        $script:PxJoins.Clear()
        $cr = Confirm-ChatqPairing -Id $pc.Id
        Check 'confirm in doubt with nothing saved: PowerShell confirms, once' (-not $cr.Error -and $cr.Label -eq 'Pixel' -and $script:pxStarts.Count -eq 1 -and
            (Get-ChatqReplyConfig).Paired -and $script:PxJoins.Count -eq 1) "$($cr.Error) $($cr.Label), pushes $($script:PxJoins.Count)"

        # --- cancel and forget ----------------------------------------------------
        foreach ($pxVerb in 'cancel', 'forget') {
            Set-PxCfgText $(if ($pxVerb -eq 'cancel') { $pxOpen } else { $pxPaired })
            Set-PxDoes 101 ''
            $script:pxStarts.Clear()
            $fr = if ($pxVerb -eq 'cancel') { Stop-ChatqPairing } else { Remove-ChatqPhone }
            $c = (Get-ChatqConfig).reply
            Check "$pxVerb in doubt, the process ended: PowerShell does it" (-not $fr.Error -and $fr.Was -and $script:pxStarts.Count -eq 1 -and
                -not $c.PSObject.Properties[$(if ($pxVerb -eq 'cancel') { 'pairing' } else { 'key' })]) "$($fr.Error) was $($fr.Was)"
            # done by the exe already: what was there before still counts
            Set-PxCfgText $(if ($pxVerb -eq 'cancel') { $pxOpen } else { $pxPaired })
            $pxAfter = Get-ChatqConfig
            foreach ($k in 'pairing', 'key') { $pxAfter.reply.PSObject.Properties.Remove($k) }
            [System.IO.File]::WriteAllText($pxKept, ($pxAfter | ConvertTo-Json -Depth 8), $utf8)
            Set-PxDoes 101 '' 0 $pxKept $script:ChatqConfigPath
            $fr = if ($pxVerb -eq 'cancel') { Stop-ChatqPairing } else { Remove-ChatqPhone }
            Check "$pxVerb in doubt after the exe's save: it still says there was one" (-not $fr.Error -and $fr.Was) "$($fr.Error) was $($fr.Was)"
        }

        # --- a process still there ------------------------------------------------
        $pxSpy = ${function:Invoke-ChatqProcess}
        ${function:Invoke-ChatqProcess} = {
            param([string]$Exe, [string[]]$ArgList, [string]$StdIn, [int]$TimeoutSec, [switch]$TimedStdIn, [scriptblock]$OnLine, [scriptblock]$OnSpawn,
                [string]$WorkDir, [hashtable]$SetEnv, [string]$LogPath, [scriptblock]$OnTick)
            if ($ArgList[0] -ne 'pair') { return & $pxRun @PSBoundParameters }
            & $OnSpawn ([pscustomobject]@{ HasExited = $false })
            [pscustomobject]@{ ExitCode = $null; Stopped = 'timeout' }
        }
        try {
            Set-PxCfgText $pxOpen
            $fr = Stop-ChatqPairing
            $cr = Confirm-ChatqPairing -Id 'abcdef'
            Check 'an exe still running: cancel and confirm write nothing here' ($fr.Code -eq 'doubt' -and $cr.Code -eq 'doubt' -and (Get-PxCfgText) -ceq $pxOpen) "$($fr.Error) | $($cr.Error)"
        }
        finally { ${function:Invoke-ChatqProcess} = $pxSpy }

        Set-PxDoes 101 ''
        $script:pxStarts.Clear()
        $cr = Confirm-ChatqTrustedPhone
        Check 'the trusted pairing in doubt: nothing, and nothing done here' ($null -eq $cr -and $script:pxStarts.Count -eq 1 -and (Get-PxCfgText) -ceq $pxOpen) "$($cr.Error)"
        Set-PxDoes 0 '{"ok":true,"code":null,"label":null}'
        Check 'the trusted pairing with nothing trusted: nothing' ($null -eq (Confirm-ChatqTrustedPhone)) ''
    }

    # --- the real exe against PowerShell's pairing --------------------------------
    if (-not $suiteChatqd) {
        Write-Host '  skip  pair-exe: no -Chatqd <chatqd.exe>, so the real exe is not run beside PowerShell''s pairing' -ForegroundColor Yellow
    }
    else {
        $env:CHATQ_CHATQD = $suiteChatqd
        $script:ChatqPairExeRefused = $null
        function Get-PxExeJoins { @(Get-ChildItem -LiteralPath $pxCap -Filter 'join-*.json' | Sort-Object { [int]($_.BaseName -replace '\D') } | ForEach-Object { (Read-ChatqJson $_.FullName).url }) }
        # one chatnotify by each engine, from the same files; what it printed
        function Invoke-PxBoth([hashtable]$A) {
            $c = Read-TestFile $script:ChatqConfigPath
            $r = Read-TestFile $script:ChatqReplyPath
            $env:CHATQ_ENGINE_PAIR = 'ps'
            $ps = (chatnotify @A 6>&1 | Out-String -Width 4000) -replace '\d\d:\d\d', 'hh:mm'
            Remove-Item env:CHATQ_ENGINE_PAIR
            Restore-TestFile $script:ChatqConfigPath $c
            Restore-TestFile $script:ChatqReplyPath $r
            $script:pxStarts.Clear()
            $rs = (chatnotify @A 6>&1 | Out-String -Width 4000) -replace '\d\d:\d\d', 'hh:mm'
            [pscustomobject]@{ Ps = $ps; Exe = $rs; Ran = ($script:pxStarts.Count -eq 1 -and $script:pxStarts[0].Code -in 0, 1) }
        }
        function Test-PxBoth([string]$Name, [hashtable]$A, [string]$Like) {
            $b = Invoke-PxBoth $A
            Check "the same words by both: $Name" ($b.Ran -and $b.Ps -ceq $b.Exe -and $b.Ps -like $Like) "started $($b.Ran)`n$($b.Ps)`n-- against --`n$($b.Exe)"
        }

        Reset-Px
        Test-PxBoth 'chatnotify -Pair' @{ Pair = $true } '*join: sent*pairing alert sent*'
        Test-PxBoth 'a code no answer has' @{ Confirm = '000000' } '*no answer with the code 000 000*'
        Test-PxBoth 'a code that is none' @{ Confirm = '12' } '*six digits*'
        Test-PxBoth '-CancelPair with a pairing open' @{ CancelPair = $true } '*pairing cancelled*'
        Test-PxBoth '-CancelPair with none' @{ CancelPair = $true } '*no pairing was waiting*'
        Test-PxBoth '-Confirm with none' @{ Confirm = '000000' } '*no pairing is waiting*'
        Test-PxBoth '-Forget with no phone' @{ Forget = $true } '*no phone was paired*'

        Reset-Px
        $null = Set-ChatqNotifyConfig @{ Reply = 'on'; TrustJoin = 'on' }
        Test-PxBoth 'chatnotify -Pair through Join alone, trusted' @{ Pair = $true } '*sent through Join alone: the first phone to answer is paired*'
        Check 'and the exe marked that pairing Join-only' ((Get-ChatqConfig).reply.pairing.joinOnly -eq $true) "$((Get-ChatqConfig).reply.pairing.joinOnly)"

        # a key the exe made opens in PowerShell, which confirms
        Reset-Px
        $px = Start-ChatqPairing
        $urls = @(Get-PxExeJoins)
        Check 'the exe starts a pairing: its push captured, no link in what it hands back' (-not $px.Error -and $px.Sent -and $null -eq $px.Link -and
            $urls.Count -eq 1 -and -not $script:PxJoins.Count -and $script:pxStarts[0].Code -eq 0) "$($px.Error), captured $($urls.Count)"
        $pc = Send-PxAnswer $urls[0] 'Exe start'
        Check 'the answer to the exe''s key is opened by PowerShell' ($pc.Label -eq 'Exe start') "$($pc.Label)"
        $env:CHATQ_ENGINE_PAIR = 'ps'
        $cr = Confirm-ChatqPairing -Id $pc.Id
        Remove-Item env:CHATQ_ENGINE_PAIR
        Check 'and PowerShell pairs that phone' (-not $cr.Error -and (Get-ChatqReplyConfig).Phone -eq 'Exe start') "$($cr.Error)"
        Test-PxBoth '-Forget with a phone paired' @{ Forget = $true } '*phone forgotten*'

        # PowerShell starts, the exe confirms what PowerShell kept
        Reset-Px
        $env:CHATQ_ENGINE_PAIR = 'ps'
        $null = Start-ChatqPairing
        Remove-Item env:CHATQ_ENGINE_PAIR
        $pc = Send-PxAnswer $script:PxJoins[0] 'PS start'
        $script:PxJoins.Clear()
        $script:pxStarts.Clear()
        $pxSaid = (chatnotify -Confirm $pc.Code 6>&1 | Out-String -Width 4000)
        Check 'the exe confirms an answer PowerShell took: paired, its alert from the exe' ($pxSaid -like '*paired - PS start - a push says so on the phone*' -and
            (Get-ChatqReplyConfig).Phone -eq 'PS start' -and $script:pxStarts[0].Code -eq 0 -and @(Get-PxExeJoins).Count -eq 1 -and -not $script:PxJoins.Count) $pxSaid

        Reset-Px
        $px = Start-ChatqPairing -Qr
        Check 'the exe''s QR code: a symbol the console lines take, the pairing marked' (-not $px.Error -and $px.Shown -and $px.Qr.Modules.Count -eq $px.Qr.Size * $px.Qr.Size -and
            $px.Qr.Size -eq 4 * $px.Qr.Version + 17 -and (Format-ChatqQrLines $px.Qr).Count -gt 10 -and (Get-ChatqConfig).reply.pairing.qr) "$($px.Error) size $($px.Qr.Size) version $($px.Qr.Version)"
    }
}
finally {
    ${function:Invoke-ChatqProcess} = $pxRun
    foreach ($n in $pxWas.Keys) { Set-Variable -Name $n -Value $pxWas[$n] -Scope Script }
    foreach ($n in $pxEnv.Keys) { [Environment]::SetEnvironmentVariable($n, $pxEnv[$n]) }
    $script:ChatqPairExeRefused = $null
}
