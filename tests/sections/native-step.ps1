# tests/sections/native-step.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'the parent-name audit'

# --- the parent-name audit (native/SPEC.md 5.6) ------------------------------
# chatqd is the parent of a probe's CLI from M4 (of a run's from M5), where a
# PowerShell was. Nothing may test a process by its name or walk a parent
# chain without being looked at first. Every function (or, at script level,
# the variable assigned) in src\ that does one of these is listed, with the
# class that says why it is safe:
#   .ProcessName        a member read (Get-Process's, or a table's entry's)
#   Get-Process -Name   a process looked up by name
#   a process name      a literal made to be matched against a name: Code or
#                       Code - Insiders, powershell or pwsh, claude or node,
#                       explorer, sihost
#   ParentProcessId     a parent's pid read (the CIM class's, the snapshot's)
#   calls Get-ChatProcessTable / Get-ChatParentProcess
#                       a reader of the process table or of a chat's parent
# One not listed fails, so a new name-keyed test cannot slip past the chatqd
# parent; one listed and gone fails too, so the list stays what the code is.
$nsPnScan = {
    param([string[]]$Files)
    $found = @{}
    $nameRx = 'Code\( - Insiders\)\?|\(powershell\|pwsh\)|\(claude\|node\)|^(explorer|sihost)$'
    foreach ($file in $Files) {
        $ast = [System.Management.Automation.Language.Parser]::ParseFile($file, [ref]$null, [ref]$null)
        foreach ($n in $ast.FindAll({ param($x) $x -is [System.Management.Automation.Language.MemberExpressionAst] -or $x -is [System.Management.Automation.Language.CommandAst] -or
                    $x -is [System.Management.Automation.Language.StringConstantExpressionAst] }, $true)) {
            $m = $null
            if ($n -is [System.Management.Automation.Language.MemberExpressionAst]) {
                if ($n.Member -is [System.Management.Automation.Language.StringConstantExpressionAst]) {
                    if ($n.Member.Value -eq 'ProcessName') { $m = '.ProcessName' } elseif ($n.Member.Value -eq 'ParentProcessId') { $m = 'ParentProcessId' }
                }
            }
            elseif ($n -is [System.Management.Automation.Language.CommandAst]) {
                $c = $n.GetCommandName()
                if ($c -eq 'Get-Process' -and @($n.CommandElements | Where-Object { $_ -is [System.Management.Automation.Language.CommandParameterAst] -and 'Name' -like "$($_.ParameterName)*" }).Count) { $m = 'Get-Process -Name' }
                elseif ($c -in 'Get-ChatProcessTable', 'Get-ChatParentProcess') { $m = "calls $c" }
            }
            elseif ($n.Value -match $nameRx) { $m = 'a process name' }
            elseif ($n.Value -match 'ParentProcessI[dD]') { $m = 'ParentProcessId' }
            if (-not $m) { continue }
            # the function it is in; at script level, the variable it is assigned to
            $o = $n.Parent; $owner = $null; $asg = $null
            while ($o) {
                if ($o -is [System.Management.Automation.Language.FunctionDefinitionAst]) { $owner = $o.Name; break }
                if (-not $asg -and $o -is [System.Management.Automation.Language.AssignmentStatementAst] -and $o.Left -is [System.Management.Automation.Language.VariableExpressionAst]) { $asg = '$' + $o.Left.VariablePath.UserPath }
                $o = $o.Parent
            }
            if (-not $owner) { $owner = $asg }
            $found["$(Split-Path -Leaf $file): $owner $m"] = $true
        }
    }
    $found
}
$nsPnWant = [ordered]@{
    # no test at all: the sign-in's start
    other = 'shell.ps1: Get-ChatShellSignInAt a process name'
}
$nsPnList = @{}
foreach ($c in $nsPnWant.GetEnumerator()) { foreach ($k in $c.Value) { $nsPnList[$k] = $c.Key } }
$nsPnGot = & $nsPnScan @(Get-ChildItem -LiteralPath (Join-Path $root 'src') -Filter '*.ps1' | ForEach-Object { $_.FullName })
$nsPnNew = @($nsPnGot.Keys | Where-Object { -not $nsPnList.ContainsKey($_) } | Sort-Object)
$nsPnGone = @($nsPnList.Keys | Where-Object { -not $nsPnGot.ContainsKey($_) } | Sort-Object)
Check 'the parent-name audit: every test of a process by its name, and every read of a parent, in src\ is listed with its class; one not listed, or listed and gone, fails' (
    -not $nsPnNew -and -not $nsPnGone) "$($nsPnGot.Count) found; new: $($nsPnNew -join '; ') / gone: $($nsPnGone -join '; ')"

# the check itself: each way of testing a name or reading a parent, planted in
# a file, is found, and found as not listed
$nsPnPlant = Join-Path $sb 'native-step-planted.ps1'
[System.IO.File]::WriteAllText($nsPnPlant, @'
function Test-Planted { param($P) $P.ProcessName -eq 'chatqd' }
function Test-PlantedByName { Get-Process -Name 'tmux' -EA SilentlyContinue }
function Get-PlantedParent { param($Id) (Get-CimInstance Win32_Process -Filter "ProcessId = $Id").ParentProcessId }
function Test-PlantedShell { param($Name) $Name -match '^(powershell|pwsh)$' }
function Get-PlantedTable { Get-ChatProcessTable }
'@, [System.Text.UTF8Encoding]::new($true))
$nsPnPlanted = & $nsPnScan @($nsPnPlant)
Remove-Item -LiteralPath $nsPnPlant -Force -EA SilentlyContinue
$nsPnPlantWant = 'native-step-planted.ps1: Test-Planted .ProcessName', 'native-step-planted.ps1: Test-PlantedByName Get-Process -Name', 'native-step-planted.ps1: Get-PlantedParent ParentProcessId',
'native-step-planted.ps1: Test-PlantedShell a process name', 'native-step-planted.ps1: Get-PlantedTable calls Get-ChatProcessTable'
Check 'a name test, a Get-Process by name, a parent read, a shell-name pattern and a process-table read planted in a file are each found, and none is listed' (
    @($nsPnPlantWant | Where-Object { $nsPnPlanted.ContainsKey($_) -and -not $nsPnList.ContainsKey($_) }).Count -eq $nsPnPlantWant.Count -and $nsPnPlanted.Count -eq $nsPnPlantWant.Count) ($nsPnPlanted.Keys -join '; ')

# --- the probe capture tool and its scrub (tests/live) ----
# Real probe outputs are kept as fixtures; what names this machine or this
# account is put away first. Built and tried on fakes only: a fake CLI
# (tests/fake-claude.cmd) makes what the real one would print. The scrub is
# tried kind by kind; the tool in-process, in a block of its own (it only
# defines its functions when dot-sourced), over the sandbox's loaded copy; its
# script file as a child, for its arguments and its exit code.
Section 'the probe capture tool'
$pcapDir = Join-Path $sb 'probe-capture'
$null = New-Item -ItemType Directory -Path $pcapDir -Force
$pcapLive = Join-Path $here 'live'
$pcapU1 = '3f2b8c1e-5a4d-4e6f-9a0b-1c2d3e4f5a6b'
$pcapU2 = '9A8B7C6D-1111-4222-8333-444455556666'
$pcapWork = 'D:\Fake Person\proj one'
$pcapProf = [string]$env:USERPROFILE
& {
    . (Join-Path $pcapLive 'probe-scrub.ps1')
    $known = @(Get-ProbeKnown @{ $pcapWork = 'C:/standin/work' })
    $esc = { param($s) $s.Replace('\', '\\') }
    $run = { param([string[]]$Lines) $st = New-ProbeScrubState; @($Lines | ForEach-Object { ConvertTo-ProbeScrubbed $_ $st $known }) }
    # each kind of id, alone: what must go, what must come
    $kinds = [ordered]@{
        'a session uuid, and the same one again, and another'  = @{ In = @("{`"session_id`":`"$pcapU1`",`"x`":`"$pcapU2`",`"again`":`"$pcapU1`"}"); Gone = @($pcapU1, $pcapU2); Has = @('00000000-0000-4000-8000-000000000001', '00000000-0000-4000-8000-000000000002') }
        'an e-mail address'                                    = @{ In = @('{"email":"jane.doe+x@corp.example.org","note":"mail me at bob@sub.host.net"}'); Gone = @('jane.doe', 'corp.example', 'bob@', 'host.net'); Has = @('user@example.com') }
        'a JWT, an sk-ant- key, an sk- key, a Bearer value'    = @{ In = @('{"a":"eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.c2lnbmF0dXJl","b":"sk-ant-api03-AbCdEfGhIjKlMnOpQr","c":"sk-abcdefghijklmnopqrstuv","d":"Bearer abcdefghijklmnop"}'); Gone = @('eyJhbGci', 'AbCdEfGh', 'abcdefghijklmnopqrstuv', 'abcdefghijklmnop"'); Has = @('standin') }
        'a token by its key, plain and inside a JSON text'     = @{ In = @('{"access_token":"tok-1","refresh_token":"tok-2","r":"{\"id_token\":\"tok-3\",\"apiKey\":\"tok-4\"}"}'); Gone = @('tok-1', 'tok-2', 'tok-3', 'tok-4'); Has = @('"access_token":"standin"', '\"id_token\":\"standin\"') }
        'an account, user, organisation and request id by key' = @{ In = @('{"account_id":"user-AbCd1234EfGh","chatgpt_account_id":"acct-77","organizationId":"org-Zz9Yy8Xx7W","request_id":"r-5551234","device_id":"dev 1"}'); Gone = @('AbCd1234', 'acct-77', 'Zz9Yy8', '5551234', 'dev 1'); Has = @('standin-account-1', 'standin-org-1', 'standin-request-1', 'standin-device-1') }
        'a prefixed id'                                        = @{ In = @('{"m":"msg_01AbCdEfGhIjKlMn","t":"toolu_01XyZ12345abcdef","r":"req_011CTabcdef1234567","o":"org-Zz9Yy8Xx7W"}'); Gone = @('01AbCdEf', 'XyZ12345', '011CTabc', 'Zz9Yy8'); Has = @('msg_00000000000000000001', 'toolu_00000000000000000001', 'req_00000000000000000001', 'org-00000000000000000001') }
        'a Windows path, plain and escaped, and a unix path'   = @{ In = @('{"a":"C:\\Users\\bob\\proj\\x.txt","b":"E:/data/somedir/y","c":"\"C:\\Temp\\z\"","d":"/home/jane/work/p","e":"/Users/jane/x","f":"/tmp/abc"}'); Gone = @('bob', 'proj', 'x.txt', 'somedir', 'Temp', 'jane', 'abc"'); Has = @('C:/standin/path', '/standin/path') }
        'the setup of the user''s Claude in an init line, plain and inside a JSON text' = @{ In = @('{"type":"system","subtype":"init","slash_commands":["my-secret-cmd","other"],"terminal_slash_commands":["mine"],"skills":["private-skill"],"agents":["my-agent"],"plugins":[{"name":"my-plugin","path":"builtin","source":"my-plugin@my-market","version":"9.9.9"}],"mcp_servers":[{"name":"my-mcp","status":"connected"}],"output_style":"terse","messaging_socket_path":"\\\\.\\pipe\\LOCAL\\cc-msg-0123456789abcdef","credential_expires_at":"2026-12-28T20:29:36.965Z","apiKeySource":"none","claude_code_version":"2.1.318"}', '{"line":"{\"slash_commands\":[\"mine2\",\"mine3\"],\"plugins\":[{\"name\":\"p2\",\"version\":\"1.0\"}],\"output_style\":\"terse\",\"messaging_socket_path\":\"\\\\\\\\.\\\\pipe\\\\LOCAL\\\\cc-msg-abcdef0123\"}"}'); Gone = @('my-secret-cmd', 'private-skill', 'my-agent', 'my-plugin', 'my-market', '9.9.9', 'my-mcp', 'terse', '0123456789abcdef', '2026-12-28', 'mine2', 'mine3', 'p2', 'abcdef0123'); Has = @('"slash_commands":[]', '"terminal_slash_commands":[]', '"skills":[]', '"agents":[]', '"plugins":[]', '"mcp_servers":[]', '\"slash_commands\":[]', '\"plugins\":[]', '"output_style":"default"', '\"output_style\":\"default\"', '"messaging_socket_path":"\\\\.\\pipe\\LOCAL\\cc-msg-standin"', '\"messaging_socket_path\":\"\\\\\\\\.\\\\pipe\\\\LOCAL\\\\cc-msg-standin\"', '"credential_expires_at":"2030-01-01T00:00:00.000Z"', '"apiKeySource":"none"', '"claude_code_version":"2.1.318"') }
        'a cf-ray value, in an error text' = @{ In = @('{"type":"error","message":"unexpected status 401 Unauthorized: x, url: https://api.openai.com/v1/responses, cf-ray: a650d76cbeb98f0b-ICN, request id: r"}'); Gone = @('a650d76cbeb98f0b', 'ICN'); Has = @('cf-ray: 0000000000000000-XXX', '401 Unauthorized') }
        'the profile, a folder the capture knew (with spaces)' = @{ In = @("{`"cwd`":`"$(& $esc $pcapWork)\\sub`",`"home`":`"$(& $esc $pcapProf)\\.claude`",`"p`":`"$($pcapWork.Replace('\', '/'))/z`"}"); Gone = @('Fake Person', 'proj one', $pcapProf.Replace('\', '\\'), '.claude'); Has = @('C:/standin/work', 'C:/standin/home') }
    }
    foreach ($name in $kinds.Keys) {
        $k = $kinds[$name]
        $o = & $run $k.In
        $text = $o -join "`n"
        $left = @($k.Gone | Where-Object { $text.Contains($_) })
        $lack = @($k.Has | Where-Object { -not $text.Contains($_) })
        $json = @($o | Where-Object { try { $null = $_ | ConvertFrom-Json; $false } catch { $true } })
        $leaks = @(Get-ProbeLeaks $text $known)
        $before = @(Get-ProbeLeaks ($k.In -join "`n") $known)
        $why = @()
        if ($left.Count) { $why += "left: $($left -join ', ')" }
        if ($lack.Count) { $why += "no stand-in: $($lack -join ', ')" }
        if ($json.Count) { $why += "no longer JSON: $($json -join ' | ')" }
        if ($leaks.Count) { $why += "still a leak: $($leaks -join ', ')" }
        if (-not $before.Count) { $why += 'the leak check saw nothing in the raw sample' }
        Check "the probe scrub takes out $name" (-not $why) ($why -join '; ')
    }
    # two uuids are two stand-ins, one uuid one, over several lines and any case
    $o = & $run @("{`"session_id`":`"$pcapU1`"}", "{`"b`":`"$pcapU2`",`"c`":`"$($pcapU1.ToUpper())`"}")
    $a = [regex]::Matches($o[0], '[0-9a-f-]{36}')[0].Value
    $b = [regex]::Matches($o[1], '[0-9a-f-]{36}')
    Check 'the probe scrub gives one id one stand-in over every line, whatever its case, and two ids two' ($b.Count -eq 2 -and $b[1].Value -ceq $a -and $b[0].Value -cne $a) "$a / $($b | ForEach-Object { $_.Value })"
    # what the classifier reads stays
    $keep = @(
        '{"type":"result","is_error":true,"result":"You''ve hit your session limit - resets 1pm (Asia/Seoul)","api_error_status":429,"model":"claude-opus-5","claude_code_version":"2.1.278"}'
        '{"type":"error","message":"You''ve hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro), visit https://chatgpt.com/codex/settings/usage to purchase more credits or try again at Sep 21st, 2026 8:37 AM."}'
        '{"rate_limit_info":{"status":"rejected","resetsAt":1793505773,"rateLimitType":"five_hour"},"usedPercent":100,"windowDurationMins":300}'
    )
    $o = & $run $keep
    Check 'the probe scrub leaves the limit words, urls, times, models and versions the classifier reads' (($o -join "`n") -ceq ($keep -join "`n")) ($o -join ' | ')
    # twice is once
    $all = @($kinds.Values | ForEach-Object { $_.In })
    $once = & $run $all
    $twice = & $run $once
    Check 'the probe scrub of a scrubbed text changes nothing' (($once -join "`n") -ceq ($twice -join "`n")) 'second pass differs'
    # the leak check on a text nobody scrubbed
    $leaks = @(Get-ProbeLeaks ($all -join "`n") $known)
    $miss = @('uuid', 'e-mail', 'a JWT', 'path', 'a value of this machine', 'a non-empty slash_commands', 'a non-empty plugins', 'this user''s output_style', 'a messaging_socket_path', 'a credential_expires_at', 'a cf-ray') | Where-Object { $w = $_; -not @($leaks | Where-Object { $_ -like "$w*" }).Count }
    Check 'the probe leak check names a session id, an address, a token, a path and a value of this machine in a raw text' (-not $miss) "missed: $($miss -join ', ')"
    # an init line with nothing of the user's in it is no leak, and the fixtures kept hold none
    $emptyInit = '{"type":"system","subtype":"init","slash_commands":[],"skills":[],"agents":[],"plugins":[],"mcp_servers":[],"output_style":"default","messaging_socket_path":"\\\\.\\pipe\\LOCAL\\cc-msg-standin","credential_expires_at":"2030-01-01T00:00:00.000Z"}'
    Check 'the probe leak check passes an init line of the stand-ins and the scrub leaves it alone' (@(Get-ProbeLeaks $emptyInit $known).Count -eq 0 -and @(& $run @($emptyInit))[0] -ceq $emptyInit) ((@(Get-ProbeLeaks $emptyInit $known) + (& $run @($emptyInit))) -join ' | ')
    $kept = @(Get-ChildItem -LiteralPath (Join-Path (Join-Path $here 'fixtures') 'probe') -Filter '*.json' -ErrorAction SilentlyContinue)
    $keptBad = @($kept | ForEach-Object { $l = @(Get-ProbeLeaks ([System.IO.File]::ReadAllText($_.FullName)) $known); if ($l.Count) { "$($_.Name): $($l -join ', ')" } })
    Check 'the probe fixtures kept in tests/fixtures/probe hold no leak the scrub looks for' (-not $keptBad) ($keptBad -join '; ')
    # the file text: what was written reads back, the same under both engines' ConvertTo-Json
    $doc = [pscustomobject]@{ provider = 'claude'; lines = @('{"a":"it''s <b> & \"c\" \\u0027"}', 'plain'); stderr = "e'r<r>`n"; exitCode = 3; stopped = 'timeout'; made = $true }
    $txt = Format-ProbeFixture $doc
    $back = try { $txt | ConvertFrom-Json } catch { $null }
    Check 'a capture is written as {provider, lines, stderr, exitCode} with stopped and made after, in LF text, quotes and angle brackets as they are' (
        $back -and $back.provider -ceq 'claude' -and @($back.lines).Count -eq 2 -and $back.lines[0] -ceq $doc.lines[0] -and $back.stderr -ceq $doc.stderr -and $back.exitCode -eq 3 -and
        $back.stopped -ceq 'timeout' -and $back.made -eq $true -and -not $txt.Contains("`r") -and $txt.EndsWith("}`n") -and $txt.Contains("it's <b> & ") -and
        (@($back.PSObject.Properties.Name) -join ',') -ceq 'provider,lines,stderr,exitCode,stopped,made') $txt
    $doc2 = [pscustomobject]@{ provider = 'codex'; lines = @(); stderr = ''; exitCode = 0; stopped = $null; made = $false }
    $back2 = try { (Format-ProbeFixture $doc2) | ConvertFrom-Json } catch { $null }
    Check 'a capture of no lines, no stop and no made is {provider, lines, stderr, exitCode} alone' ($back2 -and @($back2.lines).Count -eq 0 -and (@($back2.PSObject.Properties.Name) -join ',') -ceq 'provider,lines,stderr,exitCode') ''
}

# the tool itself, what of it runs without PowerShell's probe and app-server
# client, which went with the watcher: the made reply, the refusals, HAND
$pcapEnvWas = @{}
foreach ($n in 'CHATQ_CLAUDE', 'CHATQ_CODEX') { $pcapEnvWas[$n] = [Environment]::GetEnvironmentVariable($n) }
$pcapOut = Join-Path $pcapDir 'out'
$pcapRecorded = Join-Path (Join-Path $here 'fixtures') 'appserver'
$pcapRecordedBefore = (Get-FileHash -LiteralPath (Join-Path $pcapRecorded 'account_rateLimits_read.json')).Hash
$pcapUtf8 = New-Object System.Text.UTF8Encoding $false
$pcapNoReal = Join-Path $pcapDir 'not-a-test-stand-in.cmd'
$pcapMarker = Join-Path $pcapDir 'it-ran.txt'
[System.IO.File]::WriteAllText($pcapNoReal, "@echo off`r`necho ran > `"$pcapMarker`"`r`nexit /b 3`r`n", [System.Text.Encoding]::ASCII)
$pcapRes = @{}
try {
    $pcapRes = & {
        . (Join-Path $pcapLive 'probe-capture.ps1')
        $r = @{}
        $try = { param($sb0) try { & $sb0 } catch { "THREW $($_.Exception.Message)" } }
        $r.Made = & $try { Invoke-ProbeCapture -Case 'codex-appserver-made' -OutDir $pcapOut }
        $r.NoCase = & $try { Invoke-ProbeCapture -Case 'claude-nothing' -OutDir $pcapOut }
        $r.Again = & $try { Invoke-ProbeCapture -Case 'codex-appserver-made' -OutDir $pcapOut }
        $r.Forced = & $try { Invoke-ProbeCapture -Case 'codex-appserver-made' -OutDir $pcapOut -Force }
        # a CLI that is no stand-in under tests/ is not run without -Real
        $env:CHATQ_CLAUDE = $pcapNoReal
        $r.Hand = & $try { Invoke-ProbeCapture -Case 'claude-allowed' -OutDir (Join-Path $pcapDir 'out3') 6>&1 }
        $r
    }
}
finally { foreach ($n in $pcapEnvWas.Keys) { [Environment]::SetEnvironmentVariable($n, $pcapEnvWas[$n]) } }
$pcapRead = { param($n) $f = Join-Path $pcapOut "$n.json"; if (Test-Path -LiteralPath $f) { [System.IO.File]::ReadAllText($f, $pcapUtf8) } else { $null } }
Check 'an unknown case and a file that exists are refused; -Force writes over' (
    "$($pcapRes.Again)" -like 'THREW *codex-appserver-made.json exists (-Force to replace it)' -and "$($pcapRes.NoCase)" -like 'THREW no such case ''claude-nothing''*' -and
    "$($pcapRes.Forced)" -eq (Join-Path $pcapOut 'codex-appserver-made.json')) (($pcapRes.Again, $pcapRes.NoCase, $pcapRes.Forced) -join ' | ')
$pcapMd = & $pcapRead 'codex-appserver-made'
$pcapMdJ = if ($pcapMd) { $pcapMd | ConvertFrom-Json } else { $null }
$pcapMdLine = if ($pcapMdJ -and @($pcapMdJ.lines).Count -eq 1) { $pcapMdJ.lines[0] | ConvertFrom-Json } else { $null }
Check 'the recorded app-server reply raised to 100% is marked made, every window raised, and the recorded file untouched' (
    $pcapMdLine -and $pcapMdJ.made -eq $true -and $pcapMdLine.result.rateLimits.primary.usedPercent -eq 100 -and $pcapMdLine.result.rateLimitsByLimitId.codex.primary.usedPercent -eq 100 -and
    $pcapMdLine.result.rateLimits.limitId -ceq 'codex' -and (Get-FileHash -LiteralPath (Join-Path $pcapRecorded 'account_rateLimits_read.json')).Hash -ceq $pcapRecordedBefore) "$($pcapRes.Made) $pcapMd"
Check 'a CLI that is no stand-in under tests/ is not run without -Real: HAND, nothing written, the CLI never started' (
    -not (Test-Path -LiteralPath $pcapMarker) -and -not (Test-Path -LiteralPath (Join-Path $pcapDir 'out3')) -and ("$($pcapRes.Hand)" -like 'HAND claude-allowed : run with -Real (*not-a-test-stand-in.cmd)*')) "$($pcapRes.Hand)"

# the script as the user runs it: its arguments and its exit code
$pcapShell = (Get-Process -Id $PID).Path
$pcapCmd = Join-Path $pcapLive 'probe-capture.ps1'
$pcapList = @(& $pcapShell -NoProfile -ExecutionPolicy Bypass -File $pcapCmd -List 2>&1)
$pcapListCode = $LASTEXITCODE
$pcapCaseNames = @($pcapList | ForEach-Object { ("$_" -split ' : ')[0] })
$pcapChildOut = Join-Path $pcapDir 'child'
$pcapMade = @(& $pcapShell -NoProfile -ExecutionPolicy Bypass -File $pcapCmd -Case codex-appserver-made -OutDir $pcapChildOut 2>&1)
$pcapMadeCode = $LASTEXITCODE
$pcapMadeAgain = @(& $pcapShell -NoProfile -ExecutionPolicy Bypass -File $pcapCmd -Case codex-appserver-made -OutDir $pcapChildOut 2>&1)
$pcapAgainCode = $LASTEXITCODE
$pcapNoSuch = @(& $pcapShell -NoProfile -ExecutionPolicy Bypass -File $pcapCmd -Case nothing-such -OutDir $pcapChildOut 2>&1)
$pcapNoSuchCode = $LASTEXITCODE
Check 'probe-capture.ps1 -List names the ten cases; -Case writes the file and exits 0; again it refuses (exit 1); an unknown case exits 1' (
    $pcapListCode -eq 0 -and $pcapCaseNames.Count -eq 10 -and ($pcapCaseNames -join ',') -ceq 'claude-limited,claude-allowed,claude-logged-out,claude-offline,claude-timeout,codex-allowed,codex-logged-out,codex-offline,codex-appserver-full,codex-appserver-made' -and
    $pcapMadeCode -eq 0 -and (Test-Path -LiteralPath (Join-Path $pcapChildOut 'codex-appserver-made.json')) -and ("$($pcapMade[-1])" -like 'wrote *codex-appserver-made.json') -and
    $pcapAgainCode -eq 1 -and "$($pcapMadeAgain[-1])" -like '*exists (-Force to replace it)' -and $pcapNoSuchCode -eq 1 -and "$($pcapNoSuch[-1])" -like '*no such case ''nothing-such''*') (($pcapList + $pcapMade + $pcapMadeAgain + $pcapNoSuch) -join ' | ')
Remove-Item -LiteralPath $pcapDir -Recurse -Force -EA SilentlyContinue
