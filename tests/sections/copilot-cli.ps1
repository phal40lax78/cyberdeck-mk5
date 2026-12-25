# tests/sections/copilot-cli.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# --- Copilot CLI: a chat in a sandbox home, run, held, limited, refused --------
# The fake CLI takes copilot's own arguments (tests/fake-agent.ps1) and prints
# lines recorded from copilot 1.0.129. COPILOT_HOME is the sandbox's
# (sandbox.ps1): no case here reads the real ~/.copilot.
Section 'Copilot CLI'

$cpHome = Join-Path $sb 'copilot-cli'
$cpRec = Join-Path $sb 'copilot-rec'
$cpId = '7a819203-7777-4a77-8a77-abababababab'
$cpDir = Join-Path (Join-Path $cpHome 'session-state') $cpId
$null = New-Item -ItemType Directory -Path $cpDir -Force
$cpPath = Join-Path $cpDir 'events.jsonl'
$cpAt = (Get-Date).ToUniversalTime().AddHours(-1).ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'")
[System.IO.File]::WriteAllText($cpPath, (([ordered]@{ type = 'user.message'; data = [ordered]@{ content = 'PLAIN hello'; transformedContent = "<current_datetime>x</current_datetime>`n`nPLAIN hello" }; timestamp = $cpAt } | ConvertTo-Json -Compress -Depth 4) + "`n"), $utf8)
[System.IO.File]::WriteAllText((Join-Path $cpDir 'workspace.yaml'), "id: $cpId`ncwd: $projA`nclient_name: github/cli`nname: Copilot gamma title`nuser_named: false`ncreated_at: $cpAt`n", $utf8)
# the CLI's own bookkeeping and a folder with no events.jsonl are no chats
$null = New-Item -ItemType Directory -Path (Join-Path $cpHome 'session-state\.session-operation-locks'), (Join-Path $cpHome 'session-state\empty-one') -Force

$cpRows = @(Sync-ChatIndex -Provider copilotcli)
Check 'a Copilot CLI chat is listed from session-state: its id the folder, its title and folder from workspace.yaml' (
    $cpRows.Count -eq 1 -and $cpRows[0].Id -eq $cpId -and $cpRows[0].Title -eq 'Copilot gamma title' -and $cpRows[0].Cwd -eq $projA) "$($cpRows.Count) $($cpRows | ConvertTo-Json -Compress -Depth 4)"

$cpJ = New-TestJob 'Copilot gamma title' 'copilot plain prompt' -Cwd $projA
Check 'chatq queues it with its folder and the COPILOT_HOME it was queued under' (
    $cpJ.provider -eq 'copilotcli' -and $cpJ.sessionId -eq $cpId -and $cpJ.cwd -eq $projA -and $cpJ.home -eq $cpHome) "$($cpJ.provider) $($cpJ.sessionId) $($cpJ.cwd) $($cpJ.home)"
$cpW = New-ChatqWatchState
$env:FAKE_RECORD = $cpRec
try { Invoke-ChatqJob $cpW (Find-ChatqJob $cpJ.id) }
finally { Remove-Item env:FAKE_RECORD -EA SilentlyContinue }
$cpJ = Find-ChatqJob $cpJ.id -Exact
$cpArgv = @([System.IO.File]::ReadAllText((Join-Path $cpRec 'argv.txt')) -split "`n")
$cpEnv = [System.IO.File]::ReadAllText((Join-Path $cpRec 'copilot-env.txt'))
Check 'a Copilot CLI run: done, --resume=<id> with no -p and no mode flag, the prompt on stdin, in the chat''s folder, auto-update off' (
    $cpJ.state -eq 'done' -and $cpArgv[0] -eq '--output-format' -and $cpArgv[1] -eq 'json' -and $cpArgv -contains '--no-ask-user' -and $cpArgv -contains "--resume=$cpId" -and
    $cpArgv -notcontains '-p' -and $cpArgv -notcontains '--plan' -and $cpArgv -notcontains '--allow-all-tools' -and
    [System.IO.File]::ReadAllText((Join-Path $cpRec 'stdin.bin'), $utf8) -eq 'copilot plain prompt' -and [System.IO.File]::ReadAllText((Join-Path $cpRec 'cwd.txt')) -eq $projA -and
    $cpEnv -match '(?m)^COPILOT_AUTO_UPDATE=false\s*$' -and $cpEnv -like "*COPILOT_HOME=$cpHome*") "$($cpJ.state) $($cpJ.result.reason) | $($cpArgv -join ' ') | $cpEnv"
Check 'the prompt is found landed by its user.message line' (Test-ChatqPromptLanded $cpPath 'copilot plain prompt' $cpJ.startedAt 'copilotcli') ''
$cpEnts = @(Get-ChatqLogEntries $cpJ)
Check 'its log reads as init, the reply and the result' (
    @($cpEnts | Where-Object { $_.Type -eq 'init' }).Count -eq 1 -and @($cpEnts | Where-Object { $_.Type -eq 'text' -and $_.Text -eq 'ok' }).Count -eq 1 -and
    @($cpEnts | Where-Object { $_.Type -eq 'result' -and $_.Text -like 'exit 0*' }).Count -eq 1) (($cpEnts | ForEach-Object { "$($_.Type): $($_.Text)" }) -join ' | ')

# a tool denied for want of anyone to ask
$cpJd = New-TestJob 'Copilot gamma title' 'run it' -Cwd $projA
$env:FAKE_COPILOT = 'denied'
try { Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $cpJd.id) }
finally { Remove-Item env:FAKE_COPILOT -EA SilentlyContinue }
$cpJd = Find-ChatqJob $cpJd.id -Exact
Check 'a denied tool ends the job needs-input, naming the tool' ($cpJd.state -eq 'needs-input' -and $cpJd.result.reason -eq 'denied powershell') "$($cpJd.state) $($cpJd.result.reason)"

# held: a live copilot holds the chat's lock file
[System.IO.File]::WriteAllText((Join-Path $cpDir 'inuse.4242.lock'), "4242`n", $utf8)
$cpJh = New-TestJob 'Copilot gamma title' 'after it is closed' -Cwd $projA
$script:ChatqProcessNameSeam = { param($id) if ($id -eq 4242) { 'copilot' } }
Remove-Item -LiteralPath (Join-Path $cpRec 'argv.txt') -Force
$env:FAKE_RECORD = $cpRec
try {
    Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $cpJh.id)
    $cpH = Find-ChatqJob $cpJh.id -Exact
    Check 'a chat open in Copilot CLI waits as copilotcli-held: no run, no try counted' (
        $cpH.state -eq 'queued' -and $cpH.deferWhy -eq 'copilotcli-held' -and [int]$cpH.attempts -eq 0 -and -not (Test-Path -LiteralPath (Join-Path $cpRec 'argv.txt'))) "$($cpH.state) $($cpH.deferWhy) $($cpH.attempts)"
    # the CLI gone, its lock file left behind: no hold
    $script:ChatqProcessNameSeam = { param($id) $null }
    Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $cpJh.id)
}
finally { $script:ChatqProcessNameSeam = $null; Remove-Item env:FAKE_RECORD -EA SilentlyContinue }
$cpH = Find-ChatqJob $cpJh.id -Exact
Check 'a lock file whose process is gone holds nothing: the job runs' ($cpH.state -eq 'done') "$($cpH.state) $($cpH.result.reason)"
Remove-Item -LiteralPath (Join-Path $cpDir 'inuse.4242.lock') -Force

# the CLI's own refusal, for a lock that was not seen
$cpJu = New-TestJob 'Copilot gamma title' 'in use' -Cwd $projA
$env:FAKE_COPILOT = 'inuse'
try { Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $cpJu.id) }
finally { Remove-Item env:FAKE_COPILOT -EA SilentlyContinue }
$cpJu = Find-ChatqJob $cpJu.id -Exact
Check 'SessionInUseError holds the job too' ($cpJu.state -eq 'queued' -and $cpJu.deferWhy -eq 'copilotcli-held') "$($cpJu.state) $($cpJu.deferWhy) $($cpJu.result.reason)"
$null = Complete-ChatqJob $cpJu 'skipped' ([pscustomobject]@{ kind = 'skipped'; reason = 'test over' }) 'test over'

# limited, with no reset time given
$cpJl = New-TestJob 'Copilot gamma title' 'over the limit' -Cwd $projA
$cpW = New-ChatqWatchState
$env:FAKE_COPILOT = 'limit'
try { Invoke-ChatqJob $cpW (Find-ChatqJob $cpJl.id) }
finally { Remove-Item env:FAKE_COPILOT -EA SilentlyContinue }
$cpJl = Find-ChatqJob $cpJl.id -Exact
$cpB = $cpW.blocked[(Get-ChatqLane $cpJl)]
Check 'a 429 puts the job back and blocks its lane about 15 minutes' (
    $cpJl.state -eq 'queued' -and $cpB -and ($cpB.Until - (Get-Date)).TotalMinutes -gt 13 -and ($cpB.Until - (Get-Date)).TotalMinutes -le 15) "$($cpJl.state) $($cpB.Until)"
# the wait over, tried again: still limited waits longer, and nothing is said,
# neither a reset nobody saw nor the same limit twice
$cpB.Until = (Get-Date).AddSeconds(-1)
$cpAlertAt = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Length
$null = Confirm-ChatqAllowed $cpW $cpJl
$env:FAKE_COPILOT = 'limit'
try { Invoke-ChatqJob $cpW (Find-ChatqJob $cpJl.id) }
finally { Remove-Item env:FAKE_COPILOT -EA SilentlyContinue }
$cpJl = Find-ChatqJob $cpJl.id -Exact
$cpB = $cpW.blocked[(Get-ChatqLane $cpJl)]
$cpAlerts = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Substring($cpAlertAt)
Check 'still limited: about 30 minutes, and no second limit alert' (
    $cpJl.state -eq 'queued' -and [int]$cpJl.limitTries -eq 2 -and ($cpB.Until - (Get-Date)).TotalMinutes -gt 28 -and ($cpB.Until - (Get-Date)).TotalMinutes -le 30 -and $cpAlerts -notmatch 'mid-run|limit reset') "$($cpJl.limitTries) $($cpB.Until) $cpAlerts"
$null = Complete-ChatqJob $cpJl 'skipped' ([pscustomobject]@{ kind = 'skipped'; reason = 'test over' }) 'test over'

# signed out
$cpJa = New-TestJob 'Copilot gamma title' 'no login' -Cwd $projA
$env:FAKE_COPILOT = 'noauth'
$cpAlertAt = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Length
try { Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $cpJa.id) }
finally { Remove-Item env:FAKE_COPILOT -EA SilentlyContinue }
$cpJa = Find-ChatqJob $cpJa.id -Exact
$cpAlerts = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Substring($cpAlertAt)
Check 'no sign-in: the job waits, and the alert says copilot, then /login' ($cpJa.state -eq 'queued' -and $cpAlerts -like '*copilot, then /login*') "$($cpJa.state) $cpAlerts"
$null = Complete-ChatqJob $cpJa 'skipped' ([pscustomobject]@{ kind = 'skipped'; reason = 'test over' }) 'test over'

# a new chat: the id chosen at queue time, made by its first run
$cpNew = (New-ChatqJob -Kind new -Provider copilotcli -Cwd $projA -Prompt 'copilot a new chat').Job
Check 'a new Copilot CLI chat queues with an id and its events.jsonl path, not there yet' (
    $cpNew.provider -eq 'copilotcli' -and $cpNew.sessionId -match '^[0-9a-f-]{36}$' -and $cpNew.path -eq (Join-Path $cpHome "session-state\$($cpNew.sessionId)\events.jsonl") -and
    (Test-ChatqFreshChat $cpNew)) ($cpNew | ConvertTo-Json -Compress)
$env:FAKE_RECORD = $cpRec
try { Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $cpNew.id) }
finally { Remove-Item env:FAKE_RECORD -EA SilentlyContinue }
$cpNew = Find-ChatqJob $cpNew.id -Exact
$cpArgv = @([System.IO.File]::ReadAllText((Join-Path $cpRec 'argv.txt')) -split "`n")
Check 'its first run is --session-id with -n, never --resume' (
    $cpNew.state -eq 'done' -and $cpArgv[[array]::IndexOf($cpArgv, '--session-id') + 1] -eq $cpNew.sessionId -and $cpArgv -contains '-n' -and
    -not @($cpArgv | Where-Object { $_ -like '--resume*' }).Count -and (Test-Path -LiteralPath $cpNew.path)) "$($cpNew.state) $($cpNew.result.reason) | $($cpArgv -join ' ')"

# refusals
Check 'a mode Copilot CLI has no flag for, and a Codex sandbox, are refused' (
    (Get-ChatqModeRefusal 'copilotcli' 'acceptEdits') -like '*default, plan or bypassPermissions*' -and (Get-ChatqModeRefusal 'copilotcli' 'read-only') -like '*Codex sandbox*' -and
    -not (Get-ChatqModeRefusal 'copilotcli' 'plan') -and -not (Get-ChatqModeRefusal 'copilotcli' 'bypassPermissions')) ''
$cpHit = [pscustomobject]@{ Provider = 'copilotcli'; File = (Get-Item -LiteralPath $cpPath); Record = [pscustomobject]@{ Id = $cpId; Title = 'Copilot gamma title' } }
$cpSaid = (& { $null = Remove-ChatSession $cpHit; $null = Save-ChatArchive $cpHit } 6>&1 | Out-String -Width 400)
Check 'chatrm and archive keep a Copilot CLI chat and say where it is deleted' (
    (Test-Path -LiteralPath $cpPath) -and ([regex]::Matches($cpSaid, '/session delete')).Count -eq 2) $cpSaid

# attachments sit outside the chat's folder, which is all Copilot reads unasked
$cpJf = New-TestJob 'Copilot gamma title' 'see the file' -Cwd $projA
[System.IO.File]::WriteAllText((Join-Path $sb 'shot.png'), 'x', $utf8)
$cpL = New-ChatqRunLaunch $cpJf 'see the file' @([System.IO.FileInfo]::new((Join-Path $sb 'shot.png'))) $null
$cpAdd = [array]::IndexOf(@($cpL.Args), '--add-dir')
Check 'a Copilot CLI run with files names their folder with --add-dir' ($cpAdd -ge 0 -and @($cpL.Args)[$cpAdd + 1] -eq (Get-ChatqAttachDir $cpJf)) (@($cpL.Args) -join ' ')

# a limit or a lost sign-in is no failed try: nothing but the run itself can tell
Set-ChatqProp $cpJf 'noProgress' 4
$null = Save-ChatqJob $cpJf
$cpW = New-ChatqWatchState
$env:FAKE_COPILOT = 'noauth'
$cpAlertAt = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Length
try {
    Invoke-ChatqJob $cpW (Find-ChatqJob $cpJf.id)
    Invoke-ChatqJob $cpW (Find-ChatqJob $cpJf.id)
}
finally { Remove-Item env:FAKE_COPILOT -EA SilentlyContinue }
$cpJf = Find-ChatqJob $cpJf.id -Exact
$cpAlerts = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Substring($cpAlertAt)
Check 'a signed-out Copilot CLI job counts no try and says so once' (
    $cpJf.state -eq 'queued' -and [int]$cpJf.noProgress -eq 4 -and [regex]::Matches($cpAlerts, 'copilot, then /login').Count -eq 1) "$($cpJf.state) $($cpJf.noProgress) $cpAlerts"
$cpLane = Get-ChatqLane $cpJf
$null = Confirm-ChatqAllowed $cpW $cpJf
Check 'the unasked allowed keeps the login alert standing' ([bool]$cpW.authAlerted[$cpLane]) ''
Invoke-ChatqJob $cpW (Find-ChatqJob $cpJf.id)
Check 'a run that signs in clears it' (-not $cpW.authAlerted[$cpLane]) ''

# the phone's cap gives a mode Copilot CLI has
$cpCaps = @('acceptEdits', 'auto', 'plan' | ForEach-Object { (Limit-ChatqPhoneMode 'bypassPermissions' $_ 'copilotcli').Mode }) -join ' '
Check 'a capped Copilot CLI mode is plan under a plan cap, else default' ($cpCaps -eq 'default default plan') $cpCaps
$cpJc = New-TestJob 'Copilot gamma title' 'from the phone' -Cwd $projA
Set-ChatqProp $cpJc 'mode' 'bypassPermissions'
$null = Complete-ChatqJob $cpJc 'failed' ([pscustomobject]@{ kind = 'failed'; reason = 'test' }) 'test'
$cpRe = Reset-ChatqPhoneJob 'retry' (Find-ChatqJob $cpJc.id -Exact) 'acceptEdits'
$cpJc = Find-ChatqJob $cpJc.id -Exact
Check 'Retry from the phone requeues it in default' (-not $cpRe.Error -and $cpJc.state -eq 'queued' -and $cpJc.mode -eq 'default' -and $cpRe.Say -like '*runs in default, the phone''s limit*') "$($cpRe.Error) $($cpRe.Say)"
$null = Complete-ChatqJob $cpJc 'skipped' ([pscustomobject]@{ kind = 'skipped'; reason = 'test over' }) 'test over'

$cpPj = New-ChatqPhoneJob $cpRows[0] 'a new one from the phone' 'acceptEdits' -Mode bypassPermissions
Check 'a phone prompt capped for Copilot CLI is queued, in default' (-not $cpPj.Error -and $cpPj.Job.mode -eq 'default') "$($cpPj.Error) $($cpPj.Job.mode)"
if ($cpPj.Job) { $null = Complete-ChatqJob $cpPj.Job 'skipped' ([pscustomobject]@{ kind = 'skipped'; reason = 'test over' }) 'test over' }

# the phone's view of the chat
$cpTalk = Join-Path $sb 'copilot-talk.jsonl'
[System.IO.File]::WriteAllText($cpTalk, ((@(
                '{"type":"user.message","data":{"content":"PLAIN hello"},"timestamp":"2026-12-24T15:31:48.208Z"}'
                '{"type":"tool.execution_start","data":{"toolName":"powershell","arguments":{"command":"dir\nmore"}},"timestamp":"2026-12-24T15:31:49.000Z"}'
                '{"type":"assistant.message","data":{"content":" stub says PLAIN "},"timestamp":"2026-12-24T15:31:50.000Z"}') -join "`n") + "`n"), $utf8)
$cpTurn = Get-ChatqTurnText $cpTalk -Provider copilotcli
$cpSaidParts = (@($cpTurn.Parts) | ForEach-Object { "$($_.t):$($_.s)" }) -join '|'
Check 'the phone reads a Copilot CLI turn: the tool line and the reply' ($cpSaidParts -eq 'tool:powershell dir|text:stub says PLAIN') $cpSaidParts

# gone again: later sections count the sandbox's chats
Remove-Item -LiteralPath $cpHome -Recurse -Force
$null = Sync-ChatIndex -Provider copilotcli
