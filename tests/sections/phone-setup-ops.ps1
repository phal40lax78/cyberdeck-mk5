# tests/sections/phone-setup-ops.ps1: dot-sourced by tests/run-tests.ps1 in its
# turn, never on its own - it uses what the runner and the sections before it
# set, the phone section's New-PhPairMessage among them.
# The least it runs on in a copy of the runner: sandbox to review-regressions,
# process-runner, codex-appserver, watcher, native-step and phone.
#
# The ops of the native phone-setup window (docs/phone-setup-slint-spec.md 4,
# 10.1 P checks): Invoke-ChatqPhoneSetupOp (src/phone-setup.ps1) in this
# process on a config.json and replies.json of their own, Join's pushes and
# lookups in the seams, no watcher; and, in a Windows PowerShell of its own,
# the entry script (src/phone-setup-ops.ps1) on the sandbox's copy of the tool.
# What a check changes - config, replies, seams, functions - is put back.

Section 'phone setup ops'
$poCfgWas = Read-TestFile $script:ChatqConfigPath
$poRepWas = Read-TestFile $script:ChatqReplyPath
$poWas = @{ Join = $script:ChatqJoinSeam; Poll = $script:ChatqReplyPollSeam; Devices = $script:ChatqJoinDevicesSeam; Spawn = $script:ChatqSpawn; Watcher = $env:CHATQ_WATCHER }
$poLogWas = Read-TestFile (Join-Path $script:ChatqLogDir 'phone-setup.log')
$script:PoJoins = [System.Collections.Generic.List[string]]::new()
$script:ChatqJoinSeam = { param($u) $script:PoJoins.Add($u); $null }
$script:PhFeed = ''
$script:ChatqReplyPollSeam = { param($u) $script:PhFeed }
$script:ChatqSpawn = { $true }
$poKey = 'e' * 32
$poFresh = { param([string]$Json = '{}') [System.IO.File]::WriteAllText($script:ChatqConfigPath, $Json, $utf8); Remove-Item -LiteralPath $script:ChatqReplyPath -Force -EA SilentlyContinue }
$poJoin = { & $poFresh; $null = Set-ChatqNotifyConfig @{ ApiKey = $poKey; Device = 'aaaa1111' } }
$poOp = { param($In) Invoke-ChatqPhoneSetupOp $In }
$poJson = { param($r) $r | ConvertTo-Json -Compress -Depth 8 }
# the form the window would send back: `read`'s, as a hashtable, with the
# devices' ticks, and what was typed
$poForm = {
    param($Read, [string[]]$Ticked = @())
    $f = ConvertTo-ChatqPhoneSetupMap ($Read.form | ConvertTo-Json -Depth 8 | ConvertFrom-Json)
    $f.devices = @(@($f.devices) | ForEach-Object { @{ id = $_.id; name = $_.name; model = $_.model; type = $_.type; ticked = [bool]($Ticked -contains $_.id) } })
    $f.key = ''; $f.topic = ''; $f.token = ''
    $f
}
$poSave = { param($f, $was, [bool]$Pair = $false) & $poOp ([ordered]@{ op = 'save'; form = $f; was = $was; pair = $Pair; quiet = $false }) }

# --- read ---------------------------------------------------------------------------
& $poJoin
$null = Set-ChatqNotifyConfig @{ Ntfy = 'chatq-secret-topic-1234'; NtfyToken = 'tk_secrettoken5678'; Command = 'echo hi' }
$poR = & $poOp @{ op = 'read' }
$poText = & $poJson $poR
Check 'P-read-has-no-secret: the Join key, the ntfy topic and token, and the pairing link are in no field of read' ($poR.ok -and $poR.form.hasKey -and $poR.form.hasTopic -and $poR.form.hasToken -and
    $poText -notlike "*$poKey*" -and $poText -notlike '*chatq-secret-topic*' -and $poText -notlike '*tk_secrettoken*' -and $poText -notlike '*#v=*' -and $poText -notlike '*\/Date(*') $poText
& $poFresh
$poR = & $poOp @{ op = 'read' }
$poF = $poR.form
Check 'P-read-defaults-match-the-wpf-form: no config at all - ask and approvals in chats on, replies fresh, every event, the extras'' defaults, nothing saved, no secret' ($poR.ok -and $poF.ask -eq $true -and $poF.permit -eq $false -and $poF.permitChats -eq $true -and $poF.replyFresh -eq $true -and
    $poF.replyOn -eq $false -and $poF.live -eq $true -and $poF.toast -eq $true -and $poF.present -eq $false -and @($poF.events).Count -eq @($poF.allEvents).Count -and (@($poF.allEvents) -join ',') -eq (@($script:ChatqPhoneEvents) -join ',') -and
    $poF.from -eq '00:00' -and $poF.to -eq '07:00' -and (@($poF.urgent) -join ',') -eq 'failed' -and $poF.hasKey -eq $false -and $poF.device -eq '' -and @($poF.devices).Count -eq 3 -and
    $poF.quiet -eq [string][int](Get-ChatqQuietMinutes (Get-ChatqConfig)) -and $poF.listen -eq $false -and $poF.tunnel -eq '' -and $poR.reply.paired -eq $false -and $poR.reply.status) "$($poR.error) $(& $poJson $poF)"

# --- save: the change set ----------------------------------------------------------------
& $poJoin
$poR = & $poOp @{ op = 'read' }
$poWasForm = & $poForm $poR 'aaaa1111'
$poNow = & $poForm $poR 'aaaa1111'
$poNow.quiet = '15'; $poNow.present = $true; $poNow.toast = $false
$poNow.events = @($poNow.events | Where-Object { $_ -ne 'started' })
$poS = & $poSave $poNow $poWasForm
$poC = Get-ChatqConfig
Check 'P-save-change-set: only what differs is saved - quiet minutes, while present, toast, the events - and a fresh read comes back' ($poS.ok -and -not $poS.nothing -and $poC.quietMinutes -eq 15 -and $poC.phoneWhilePresent -eq $true -and $poC.toast -eq $false -and
    @($poC.phoneEvents) -notcontains 'started' -and @($poC.phoneEvents) -contains 'done' -and $poS.read.form.quiet -eq '15' -and $poS.read.form.toast -eq $false -and $poS.next.pair -eq $false -and $null -eq $poS.next.ask) "$($poS.code) $($poS.error) $(& $poJson $poC)"
$poS = & $poSave (& $poForm (& $poOp @{ op = 'read' }) 'aaaa1111') (& $poForm (& $poOp @{ op = 'read' }) 'aaaa1111')
Check 'P-save with nothing changed: nothing is true, ok, no read' ($poS.ok -and $poS.nothing -eq $true -and -not $poS.PSObject.Properties['read'] -and -not $poS.Contains('read')) (& $poJson $poS)

# --- save: the refusals --------------------------------------------------------------------
& $poJoin
$poR = & $poOp @{ op = 'read' }
$poCfgBefore = Read-TestFile $script:ChatqConfigPath
$poRef = { param([string]$Name, [scriptblock]$Mut)
    $w = & $poForm $poR 'aaaa1111'; $f = & $poForm $poR 'aaaa1111'; & $Mut $f
    $s = & $poSave $f $w
    [pscustomobject]@{ Name = $Name; Ok = $s.ok; Code = $s.code; Error = $s.error; Same = ((Read-TestFile $script:ChatqConfigPath) -eq $poCfgBefore) }
}
$poRefs = @(
    (& $poRef 'need-device' { param($f) $f.devices = @($f.devices | ForEach-Object { $_.ticked = $false; $_ }) })
    (& $poRef 'need-event' { param($f) $f.events = @() })
    (& $poRef 'bad-quiet' { param($f) $f.quiet = '1441' })
    (& $poRef 'bad-quiet' { param($f) $f.quiet = 'abc' })
    (& $poRef 'ntfy-no-topic' { param($f) $f.server = 'https://ntfy.example' })
    (& $poRef 'ntfy-no-topic' { param($f) $f.token = 'tk' })
    (& $poRef 'ntfy-https' { param($f) $f.topic = 't-topic'; $f.server = 'http://ntfy.example' })
    (& $poRef 'bad-usage' { param($f) $f.usage = $true; $f.usageAt = 'abc' })
    (& $poRef 'bad-quiet-hours' { param($f) $f.quietHours = $true; $f.from = '07:00'; $f.to = '07:00' })
    (& $poRef 'bad-quiet-hours' { param($f) $f.quietHours = $true; $f.from = 'x'; $f.to = '07:00' })
)
$poTexts = @{ 'need-device' = 'Tick at least one device.'; 'need-event' = 'Tick at least one event.'; 'bad-quiet' = 'Quiet minutes: a whole number from 0 to 1440.'
    'ntfy-no-topic' = 'ntfy: a server or token needs the topic too.'; 'ntfy-https' = 'ntfy server: https only, like https://ntfy.sh'; 'bad-usage' = 'Usage: up to three whole percents from 1 to 99.'
    'bad-quiet-hours' = 'Quiet hours: times like 07:00, and not the same twice.' }
$poBad = @($poRefs | Where-Object { $_.Ok -or $_.Code -cne $_.Name -or $_.Error -cne $poTexts[$_.Name] -or -not $_.Same })
Check 'P-save-refusals: each condition has its code and the WPF text, and saves nothing' ($poRefs.Count -eq 10 -and -not $poBad.Count) (($poBad | ForEach-Object { "$($_.Name)/$($_.Code)/$($_.Error)/$($_.Same)" }) -join ' | ')
$poW = & $poForm $poR 'aaaa1111'; $poF2 = & $poForm $poR 'aaaa1111'; $poF2.usage = $false; $poF2.usageAt = 'abc'
$poCs = Get-ChatqPhoneSetupChangeSet $poF2 $poW
Check 'P-save-refusals: a bad usage text with Usage unticked is ignored and not saved' (-not $poCs.Error -and -not $poCs.Changes.ContainsKey('UsageAt')) "$($poCs.Error) $($poCs.Changes.Keys -join ',')"
# VS Code tasks: read carries the row, a bad seconds text is refused only while ticked, tick and seconds are changes
$poTk = & $poOp @{ op = 'read' }
Check 'P-save-tasks: read carries tasks on and the seconds as text (30 by default)' ($poTk.form.tasks -eq $true -and $poTk.form.taskMin -ceq '30') "$($poTk.form.tasks) [$($poTk.form.taskMin)]"
$poW = & $poForm $poR 'aaaa1111'; $poF2 = & $poForm $poR 'aaaa1111'; $poF2.tasks = $true; $poF2.taskMin = '1.5'
$poS = & $poSave $poF2 $poW
Check 'P-save-tasks: a bad seconds text while ticked is refused as bad-task-min and saves nothing' (-not $poS.ok -and $poS.code -ceq 'bad-task-min' -and $poS.error -ceq 'VS Code tasks: a whole number of seconds from 0 to 86400.' -and (Read-TestFile $script:ChatqConfigPath) -eq $poCfgBefore) "$($poS.code) $($poS.error)"
$poW = & $poForm $poR 'aaaa1111'; $poF2 = & $poForm $poR 'aaaa1111'; $poF2.tasks = $false; $poF2.taskMin = 'abc'
$poCs = Get-ChatqPhoneSetupChangeSet $poF2 $poW
Check 'P-save-tasks: unticked, a bad seconds text is ignored and only TaskAlerts=false is saved' (-not $poCs.Error -and $poCs.Changes.ContainsKey('TaskAlerts') -and $poCs.Changes.TaskAlerts -eq $false -and -not $poCs.Changes.ContainsKey('TaskMinSeconds')) "$($poCs.Error) $($poCs.Changes.Keys -join ',')"
$poW = & $poForm $poR 'aaaa1111'; $poF2 = & $poForm $poR 'aaaa1111'; $poF2.taskMin = ' 90 '
# replies already chosen: a fresh setup would add Reply to the change set, as in $poCase
$poW.replyFresh = $false; $poF2.replyFresh = $false
$poCs = Get-ChatqPhoneSetupChangeSet $poF2 $poW
Check 'P-save-tasks: a new seconds text is the change TaskMinSeconds, trimmed, and nothing else' (-not $poCs.Error -and $poCs.Changes.Count -eq 1 -and "$($poCs.Changes.TaskMinSeconds)" -ceq '90') "$($poCs.Error) $($poCs.Changes.Keys -join ',') [$($poCs.Changes.TaskMinSeconds)]"
& $poFresh
$poFirst = & $poForm (& $poOp @{ op = 'read' }) @()
$poFirst2 = & $poForm (& $poOp @{ op = 'read' }) @()
$poFirst2.quiet = '7'
$poS = & $poSave $poFirst2 $poFirst
Check 'P-save-refusals: a first setup with no device ticked saves (there is no saved device to lose)' ($poS.ok -and (Get-ChatqConfig).quietMinutes -eq 7) "$($poS.code) $($poS.error)"

# the same input outside each condition: no refusal
& $poJoin
$poR = & $poOp @{ op = 'read' }
$poOk = @(
    @{ N = 'quiet 0'; M = { param($f, $w) $f.quiet = '0' } }
    @{ N = 'quiet 1440'; M = { param($f, $w) $f.quiet = '1440' } }
    @{ N = 'ntfy server with the topic typed'; M = { param($f, $w) $f.topic = 't-topic'; $f.server = 'https://ntfy.example' } }
    @{ N = 'ntfy token with a topic already saved'; M = { param($f, $w) $f.hasTopic = $true; $f.token = 'tk' } }
    @{ N = 'usage 1 and 99'; M = { param($f, $w) $f.usage = $true; $f.usageAt = '1, 99' } }
    @{ N = 'quiet hours over midnight'; M = { param($f, $w) $f.quietHours = $true; $f.from = '22:00'; $f.to = '07:00' } }
    @{ N = 'every event ticked'; M = { param($f, $w) $f.events = @($f.allEvents) } }
    @{ N = 'a device ticked'; M = { param($f, $w) $f.quiet = '3' } }
) | ForEach-Object {
    $w = & $poForm $poR 'aaaa1111'; $f = & $poForm $poR 'aaaa1111'; & $_.M $f $w
    $cs = Get-ChatqPhoneSetupChangeSet $f $w
    [pscustomobject]@{ Name = $_.N; Error = $cs.Error }
}
$poBad = @($poOk | Where-Object { $_.Error })
Check 'P-save-refusals: the same input just outside each condition has no refusal' (@($poOk).Count -eq 8 -and -not $poBad.Count) (($poBad | ForEach-Object { "$($_.Name): $($_.Error)" }) -join ' | ')

# every key of the change set, from a form and a was
$poDevs = { param([string[]]$Ticked, [string]$B = 'Tab') @(@{ id = 'aaaa1111'; name = 'Pixel 8'; ticked = [bool]($Ticked -contains 'aaaa1111') }, @{ id = 'bbbb2222'; name = $B; ticked = [bool]($Ticked -contains 'bbbb2222') }) }
$poCase = { param([string]$Name, [scriptblock]$Mut, [hashtable]$Want, [bool]$Paired = $false)
    $w = & $poForm $poR 'aaaa1111'; $f = & $poForm $poR 'aaaa1111'
    $w.device = 'aaaa1111'; $w.deviceName = 'Pixel 8'; $f.devices = & $poDevs 'aaaa1111'
    # replies already chosen (off): a fresh setup would add Reply=off to every case
    $w.replyFresh = $false; $f.replyFresh = $false
    & $Mut $f $w
    $cs = Get-ChatqPhoneSetupChangeSet $f $w -Paired $Paired
    $got = @{}; foreach ($k in $cs.Changes.Keys) { $got[$k] = (@($cs.Changes[$k]) | ForEach-Object { [string]$_ }) -join ',' }
    $diff = @($Want.Keys | Where-Object { -not $got.ContainsKey($_) -or $got[$_] -cne ((@($Want[$_]) | ForEach-Object { [string]$_ }) -join ',') }) + @($got.Keys | Where-Object { -not $Want.ContainsKey($_) })
    [pscustomobject]@{ Name = $Name; Diff = $diff; Got = (($got.Keys | Sort-Object | ForEach-Object { "$_=$($got[$_])" }) -join ' '); Pair = $cs.Pair; Error = $cs.Error }
}
$poCases = @(
    (& $poCase 'nothing differs' { param($f, $w) } @{})
    (& $poCase 'another device' { param($f, $w) $f.devices = & $poDevs 'bbbb2222' } @{ Device = 'bbbb2222'; DeviceName = 'Tab' })
    (& $poCase 'two devices' { param($f, $w) $f.devices = & $poDevs 'aaaa1111', 'bbbb2222' } @{ Device = 'aaaa1111,bbbb2222'; DeviceName = 'Pixel 8,Tab' })
    (& $poCase 'a new device with no name: the old names go' { param($f, $w) $f.devices = & $poDevs 'bbbb2222' '' } @{ Device = 'bbbb2222'; DeviceName = '' })
    (& $poCase 'a name with a comma: the names go' { param($f, $w) $f.devices = & $poDevs 'bbbb2222' 'Ta,b' } @{ Device = 'bbbb2222'; DeviceName = '' })
    (& $poCase 'the same device, its name now known' { param($f, $w) $w.deviceName = '' } @{ DeviceName = 'Pixel 8' })
    (& $poCase 'the same device, the same name' { param($f, $w) $w.deviceName = 'Pixel 8' } @{})
    (& $poCase 'a key typed' { param($f, $w) $f.key = '  ' + ('k' * 32) + ' ' } @{ ApiKey = ('k' * 32) })
    (& $poCase 'a topic typed' { param($f, $w) $f.topic = 'my-topic' } @{ Ntfy = 'my-topic' })
    (& $poCase 'a server, trailing slash cut' { param($f, $w) $f.hasTopic = $true; $f.server = 'https://ntfy.example/' } @{ NtfyServer = 'https://ntfy.example' })
    (& $poCase 'a token' { param($f, $w) $f.hasTopic = $true; $f.token = 'tk' } @{ NtfyToken = 'tk' })
    (& $poCase 'the server emptied: back to ntfy.sh' { param($f, $w) $w.server = 'https://ntfy.example'; $f.server = '' } @{ NtfyServer = 'https://ntfy.sh' })
    (& $poCase 'a command' { param($f, $w) $f.command = 'echo x' } @{ Command = 'echo x' })
    (& $poCase 'the command emptied' { param($f, $w) $w.command = 'echo x'; $f.command = '' } @{ Command = '' })
    (& $poCase 'command links on' { param($f, $w) $f.commandLinks = $true } @{ CommandLinks = 'on' })
    (& $poCase 'command links off' { param($f, $w) $w.commandLinks = $true; $f.commandLinks = $false } @{ CommandLinks = 'off' })
    (& $poCase 'permit on' { param($f, $w) $f.permit = $true; $w.permit = $false } @{ Permit = 'on' })
    (& $poCase 'permit off' { param($f, $w) $f.permit = $false; $w.permit = $true } @{ Permit = 'off' })
    (& $poCase 'approvals in chats on' { param($f, $w) $f.permitChats = $true; $w.permitChats = $false } @{ PermitChats = 'on' })
    (& $poCase 'approvals in chats off' { param($f, $w) $f.permitChats = $false; $w.permitChats = $true } @{ PermitChats = 'off' })
    (& $poCase 'a window that sends no permitChats leaves it' { param($f, $w) $f.Remove('permitChats'); $w.permitChats = $true } @{})
    (& $poCase 'ask on' { param($f, $w) $f.ask = $true; $w.ask = $false } @{ Ask = 'on' })
    (& $poCase 'ask off' { param($f, $w) $f.ask = $false; $w.ask = $true } @{ Ask = 'off' })
    (& $poCase 'toast off' { param($f, $w) $f.toast = $false; $w.toast = $true } @{ Toast = 'off' })
    (& $poCase 'toast on' { param($f, $w) $f.toast = $true; $w.toast = $false } @{ Toast = 'on' })
    (& $poCase 'live off' { param($f, $w) $f.live = $false; $w.live = $true } @{ LiveAlerts = $false })
    (& $poCase 'trust join on' { param($f, $w) $f.trustJoin = $true; $w.trustJoin = $false } @{ TrustJoin = $true })
    (& $poCase 'while present' { param($f, $w) $f.present = $true; $w.present = $false } @{ WhilePresent = $true })
    (& $poCase 'quiet minutes' { param($f, $w) $f.quiet = '20'; $w.quiet = '5' } @{ QuietMinutes = 20 })
    (& $poCase 'replies off, was on' { param($f, $w) $f.replyOn = $false; $w.replyOn = $true } @{ Reply = 'off' })
    (& $poCase 'replies unticked at first setup' { param($f, $w) $f.replyOn = $false; $w.replyOn = $false; $w.replyFresh = $true } @{ Reply = 'off' })
    (& $poCase 'replies on, a phone paired' { param($f, $w) $f.replyOn = $true; $w.replyOn = $false } @{ Reply = 'on' } $true)
    (& $poCase 'some events' { param($f, $w) $f.events = @('done', 'failed'); $w.events = @($f.allEvents) } @{ Events = @('done', 'failed') })
    (& $poCase 'every event: all' { param($f, $w) $f.events = @($f.allEvents); $w.events = @('done') } @{ Events = 'all' })
    (& $poCase 'board: full text' { param($f, $w) $f.full = $true; $w.full = $false } @{ FullText = $true })
    (& $poCase 'board: compose' { param($f, $w) $f.compose = $true; $w.compose = $false } @{ Compose = $true })
    (& $poCase 'board: listen always' { param($f, $w) $f.listen = $true; $w.listen = $false } @{ Listen = 'always' })
    (& $poCase 'board: listen alerts' { param($f, $w) $f.listen = $false; $w.listen = $true } @{ Listen = 'alerts' })
    (& $poCase 'board: a tunnel' { param($f, $w) $f.tunnel = 'my-box'; $w.tunnel = '' } @{ Tunnel = 'my-box' })
    (& $poCase 'board: the tunnel emptied is off' { param($f, $w) $f.tunnel = ''; $w.tunnel = 'my-box' } @{ Tunnel = 'off' })
    (& $poCase 'board: a relay' { param($f, $w) $f.relay = ' https://relay.example/ '; $w.relay = '' } @{ Relay = 'https://relay.example' })
    (& $poCase 'board: the relay emptied is off' { param($f, $w) $f.relay = ''; $w.relay = 'https://relay.example' } @{ Relay = 'off' })
    (& $poCase 'extras: usage on' { param($f, $w) $f.usage = $true; $f.usageAt = '80, 90'; $w.usage = $false; $w.usageAt = '' } @{ UsageAlerts = $true; UsageAt = '80,90' })
    (& $poCase 'extras: usage boxes, an empty one between is dropped' { param($f, $w) $f.usage = $true; $w.usage = $true; $f.usageAt = '75, , 90'; $w.usageAt = '90' } @{ UsageAt = '75,90' })
    (& $poCase 'extras: usage boxes, an empty one added and left is dropped' { param($f, $w) $f.usage = $true; $w.usage = $true; $f.usageAt = '75, '; $w.usageAt = '90' } @{ UsageAt = '75' })
    (& $poCase 'extras: usage boxes, one added and left empty is no change' { param($f, $w) $f.usage = $true; $w.usage = $true; $f.usageAt = '90, '; $w.usageAt = '90' } @{})
    (& $poCase 'extras: reset' { param($f, $w) $f.reset = $true; $w.reset = $false } @{ UsageReset = $true })
    (& $poCase 'extras: quiet hours on' { param($f, $w) $f.quietHours = $true; $f.from = '22:00'; $f.to = '07:00'; $w.quietHours = $false } @{ QuietHours = '22:00-07:00' })
    (& $poCase 'extras: say' { param($f, $w) $f.say = @('done'); $w.say = @() } @{ Say = 'done' })
)
$poBad = @($poCases | Where-Object { $_.Diff.Count -or $_.Error })
Check 'P-save-change-set: each key from a form and a was - the devices both ways and its empty names, the typed secrets, ntfy, command, switches, events, replies, board and extras' (@($poCases).Count -eq 49 -and -not $poBad.Count) (($poBad | ForEach-Object { "$($_.Name): got [$($_.Got)] off at [$($_.Diff -join ',')] $($_.Error)" }) -join ' | ')
$poPr = & $poCase 'replies on, no phone paired: a pairing, not a setting' { param($f, $w) $f.replyOn = $true; $w.replyOn = $false } @{}
Check 'P-save-change-set: replies on with no phone paired saves no Reply, it is a pairing' ($poPr.Pair -eq $true -and -not $poPr.Diff.Count) "$($poPr.Got) pair $($poPr.Pair)"

# --- save: the usable ticks and quiet hours ------------------------------------------------------
& $poJoin
$poR = & $poOp @{ op = 'read' }
$poW = & $poForm $poR 'aaaa1111'; $poF3 = & $poForm $poR 'aaaa1111'
$poF3.quietHours = $true; $poF3.from = '22:00'; $poF3.to = '07:00'
$poF3.urgent = @('failed', 'done'); $poF3.urgentUsable = @('done')
$poF3.say = @('done', 'test'); $poF3.sayUsable = @('test'); $poF3.sayEnabled = $true
$poS = & $poSave $poF3 $poW
$poC = Get-ChatqConfig
Check 'P-save-usable-ticks: Urgent and Say take only the boxes that can be ticked, in the panel''s order' ($poS.ok -and (@($poC.quietHours.urgent) -join ',') -eq 'done' -and (@($poC.join.say) -join ',') -eq 'test' -and $poC.quietHours.from -eq '22:00' -or
    ($poS.ok -and (Get-ChatqQuietHours $poC).Text -eq '22:00-07:00' -and (@($poC.quietHours.urgent) -join ',') -eq 'done' -and (@($poC.join.say) -join ',') -eq 'test')) "$($poS.code) $($poS.error) $(& $poJson $poC)"
$poW2 = & $poForm (& $poOp @{ op = 'read' }) 'aaaa1111'; $poF4 = & $poForm (& $poOp @{ op = 'read' }) 'aaaa1111'
$poF4.quietHours = $false; $poW2.quietHours = $false
$poOff = (Get-ChatqPhoneSetupChangeSet $poF4 $poW2).Changes
$poW2.quietHours = $true
$poOn = (Get-ChatqPhoneSetupChangeSet $poF4 $poW2).Changes
Check 'P-save-quiet-hours-off-only-if-on: QuietHours off is sent only when the file had them on' (-not $poOff.ContainsKey('QuietHours') -and $poOn.QuietHours -eq 'off') "$($poOff.Keys -join ',') / $($poOn.Keys -join ',')"

# --- save: the pairing rules ---------------------------------------------------------------------
& $poFresh
$poR = & $poOp @{ op = 'read' }
$poW = & $poForm $poR @(); $poF5 = & $poForm $poR @(); $poF5.replyOn = $true
$n0 = $script:PoJoins.Count
$poS = & $poSave $poF5 $poW
Check 'P-save-first-setup-drops-default-pairing: the default tick with no way to the phone saves nothing, says nothing and starts nothing' ($poS.ok -and $poS.nothing -eq $true -and $script:PoJoins.Count -eq $n0 -and -not (Get-ChatqConfig).PSObject.Properties['reply']) "$($poS.code) $(& $poJson $poS)"
$poS = & $poSave $poF5 $poW $true
Check 'P-save-no-way: Pair phone pressed with no way to the phone is no-way, and Reply is not written' (-not $poS.ok -and $poS.code -eq 'no-way' -and $poS.error -eq 'Pairing needs Join or an ntfy topic first.' -and -not (Get-ChatqConfig).PSObject.Properties['reply']) "$($poS.code) $($poS.error)"
$poF5.commandLinks = $true
$poS = & $poSave $poF5 $poW $true
Check 'P-save-no-way: the command way ticked but no command is still no way' (-not $poS.ok -and $poS.code -eq 'no-way') "$($poS.code) $($poS.error)"
$poF5.command = 'echo {link}'
$poS = & $poSave $poF5 $poW $true
Check 'P-save-no-way: with the command way - the links ticked and a command typed - Pair phone is a way: saved, next.pair true, Reply on' ($poS.ok -and $poS.code -ne 'no-way' -and $poS.next.pair -eq $true -and (Get-ChatqConfig).reply.on -eq $true -and (Get-ChatqConfig).command -eq 'echo {link}') "$($poS.code) $($poS.error) $(& $poJson $poS.next)"
& $poJoin
$null = Set-ChatqNotifyConfig @{ Reply = 'off' }
$poR = & $poOp @{ op = 'read' }
$poW = & $poForm $poR 'aaaa1111'; $poF6 = & $poForm $poR 'aaaa1111'; $poF6.replyOn = $true; $poF6.ask = $false
$poS = & $poSave $poF6 $poW
Check 'P-save-holds-ask-when-pairing: replies on with Join set up and no phone: reply.on written first, next.pair true, the question hook held for the next Save' ($poS.ok -and $poS.next.pair -eq $true -and $poS.next.ask -eq 'off' -and $poS.next.askHeld -eq $true -and
    (Get-ChatqConfig).reply.on -eq $true) "$($poS.code) $($poS.error) $(& $poJson $poS.next)"
$poF7 = & $poForm $poR 'aaaa1111'; $poF7.ask = $false
$poS = & $poSave $poF7 $poW
Check 'P-save: Ask off alone is not saved by Set-ChatqNotifyConfig but handed on - next.ask off, not held' ($poS.ok -and $poS.next.ask -eq 'off' -and $poS.next.askHeld -eq $false -and $poS.next.pair -eq $false) (& $poJson $poS)

# --- devices ---------------------------------------------------------------------------------------
$script:PoUrls = [System.Collections.Generic.List[string]]::new()
$script:PoAnswer = '{"success":true,"records":[{"deviceId":"aaaa1111","deviceName":"Pixel 8","deviceType":2,"model":"Pixel 8 Pro"}]}'
$script:ChatqJoinDevicesSeam = { param($u) $script:PoUrls.Add($u); if ($script:PoAnswer -is [scriptblock]) { & $script:PoAnswer } else { $script:PoAnswer } }
& $poJoin
$poD = & $poOp @{ op = 'devices'; key = '' }
Check 'P-devices-saved-key: an empty key looks up with the saved one; the groups follow the devices' ($poD.ok -and $script:PoUrls[0] -like "*apikey=$poKey*" -and $poD.devices[0].id -eq 'aaaa1111' -and $poD.devices[0].name -eq 'Pixel 8' -and
    @($poD.devices).Count -eq 4 -and $poD.devices[3].id -eq 'group.all') "$($poD.code) $($script:PoUrls -join ' ')"
$poD = & $poOp @{ op = 'devices'; key = 'https://x.example/sendPush?apikey=KEYFROMURL1&deviceId=abc&title=x' }
Check 'P-devices-typed-url: a pasted push URL is taken apart: its key is the one asked with' ($poD.ok -and $script:PoUrls[$script:PoUrls.Count - 1] -like '*apikey=KEYFROMURL1' -and $script:PoUrls[$script:PoUrls.Count - 1] -notlike '*deviceId*') ($script:PoUrls -join ' ')
$poCases = [System.Collections.Generic.List[object]]::new()
$poCases.Add(@('{"success":false,"userAuthError":true}', 'join-refused'))
$poCases.Add(@('{"success":false,"errorMessage":"nope"}', 'join-error'))
$poCases.Add(@('nothing', 'join-error'))
$poCases.Add(@('', 'join-error'))
$poCases.Add(@({ throw 'could not connect to https://joinjoaomgcd.appspot.com/x?apikey=SECRETKEY99' }, 'join-unreachable'))
$poCases.Add(@({ throw ([System.Net.WebException]::new('timed out', [System.Net.WebExceptionStatus]::Timeout)) }, 'join-timeout'))
$poCases.Add(@({ throw ([System.InvalidOperationException]::new('outer', [System.Net.WebException]::new('inner', [System.Net.WebExceptionStatus]::Timeout))) }, 'join-timeout'))
$poCodes = foreach ($a in $poCases) {
    $script:PoAnswer = $a[0]
    $r = & $poOp @{ op = 'devices'; key = 'typedkey' }
    [pscustomobject]@{ Want = $a[1]; Code = $r.code; Ok = $r.ok; Error = [string]$r.error }
}
$poBad = @($poCodes | Where-Object { $_.Ok -or $_.Code -cne $_.Want })
Check 'P-devices-codes: Join refused, Join said no, nothing back, not reachable, timed out (also as an inner exception)' (@($poCodes).Count -eq 7 -and -not $poBad.Count) (($poBad | ForEach-Object { "$($_.Want)/$($_.Code)" }) -join ' | ')
$poU = @($poCodes | Where-Object { $_.Want -eq 'join-unreachable' })[0]
$poLogNow = Read-TestFile (Join-Path $script:ChatqLogDir 'phone-setup.log')
Check 'P-devices-error-has-no-key: the key in a failure text is scrubbed, in the error and in the log line' ($poU.Error -like '*apikey=...*' -and $poU.Error -notlike '*SECRETKEY99*' -and $poLogNow -like '*devices: join-unreachable - *' -and $poLogNow -notlike '*SECRETKEY99*') "$($poU.Error)"
& $poFresh
$poD = & $poOp @{ op = 'devices'; key = '' }
Check 'P-devices with no key anywhere: no-key, and no lookup was made' (-not $poD.ok -and $poD.code -eq 'no-key' -and @($poD.devices).Count -eq 0) "$($poD.code)"
$script:ChatqJoinDevicesSeam = $poWas.Devices

# --- test ----------------------------------------------------------------------------------------------
& $poFresh
$poT = & $poOp @{ op = 'test' }
Check 'P-test-no-channel: no phone channel is no-channel, not sent' (-not $poT.ok -and $poT.code -eq 'no-channel' -and $poT.sent -eq $false) "$($poT.code) $($poT.error)"
& $poJoin
$n0 = $script:PoJoins.Count
$poT = & $poOp @{ op = 'test' }
Check 'P-test-sent: one push, sent true, no error' ($poT.ok -and $poT.sent -eq $true -and $script:PoJoins.Count -eq $n0 + 1 -and (Get-JoinPush $script:PoJoins[$script:PoJoins.Count - 1]).Q['text'] -like "chatq reaches this device*$([Environment]::MachineName)") "$($poT.code) $($poT.error)"
$script:ChatqJoinSeam = { param($u) $script:PoJoins.Add($u); 'join is down' }
$poT = & $poOp @{ op = 'test' }
$script:ChatqJoinSeam = { param($u) $script:PoJoins.Add($u); $null }
Check 'P-test-not-sent: a push that does not go is not-sent with the backend''s text, and the error is a string, not a throw' (-not $poT.ok -and $poT.code -eq 'not-sent' -and $poT.sent -eq $false) "$($poT.code) $($poT.error)"

# --- pair ---------------------------------------------------------------------------------------------
& $poFresh
$poP = & $poOp @{ op = 'pair' }
Check 'P-pair-codes: no way to carry the link is no-link-channel, nothing sent, nothing written' (-not $poP.ok -and $poP.code -eq 'no-link-channel' -and $poP.sent -eq $false -and $null -eq $poP.until) "$($poP.code) $($poP.error)"
& $poJoin
$null = Set-ChatqNotifyConfig @{ TrustJoin = 'off' }
$script:ChatqJoinSeam = { param($u) $script:PoJoins.Add($u); 'join is down' }
$poPn = & $poOp @{ op = 'pair' }
$script:ChatqJoinSeam = { param($u) $script:PoJoins.Add($u); $null }
$poRsaFn = ${function:New-ChatqRsa}; $poSaveFn = ${function:Save-ChatqConfig}; $poQrFn = ${function:New-ChatqQrCode}
${function:New-ChatqRsa} = { throw 'no rsa here' }
try { $poPk = & $poOp @{ op = 'pair' } } finally { ${function:New-ChatqRsa} = $poRsaFn }
${function:Save-ChatqConfig} = { throw 'disk full' }
try { $poPs = & $poOp @{ op = 'pair' } } finally { ${function:Save-ChatqConfig} = $poSaveFn }
${function:New-ChatqQrCode} = { throw 'no qr here' }
try { $poPq = & $poOp @{ op = 'pairqr' } } finally { ${function:New-ChatqQrCode} = $poQrFn }
Check 'P-pair-codes: not-sent (Join said no), keypair, config-save and qr each have their code, sent false, nothing claimed' (-not $poPn.ok -and $poPn.code -ceq 'not-sent' -and $poPn.sent -eq $false -and $poPn.error -like '*join is down*' -and -not $poPk.ok -and $poPk.code -ceq 'keypair' -and
    -not $poPs.ok -and $poPs.code -ceq 'config-save' -and -not $poPq.ok -and $poPq.code -ceq 'qr' -and $null -eq $poPq.qr) "$($poPn.code) $($poPk.code) $($poPs.code) $($poPq.code)"
& $poJoin
$null = Set-ChatqNotifyConfig @{ TrustJoin = 'off' }
$poP = & $poOp @{ op = 'pair' }
$poPt = & $poJson $poP
Check 'P-pair-until-is-iso: until is an ISO string with its offset, never \/Date(, and the op sent the pairing alert' ($poP.ok -and $poP.sent -eq $true -and $poP.until -match '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(Z|[+-]\d\d:\d\d)$' -and $poPt -notlike '*Date(*' -and
    ([datetime]$poP.until) -gt (Get-Date) -and $poP.trusted -eq $false -and $poP.paired -eq $false) $poPt
# Join alone, replies trusted and an answer already in: paired inside the op
& $poJoin
$null = Set-ChatqNotifyConfig @{ Reply = 'on'; TrustJoin = 'on' }
$poTrustFn = ${function:Confirm-ChatqTrustedPairing}
${function:Confirm-ChatqTrustedPairing} = {
    $c = Get-ChatqConfig
    Set-ChatqProp $c.reply 'key' ([pscustomobject](Protect-ChatqSecret (ConvertTo-ChatqB64Url (New-ChatqRandomBytes 32))))
    Save-ChatqConfig $c
}
try { $poP = & $poOp @{ op = 'pair' } }
finally { ${function:Confirm-ChatqTrustedPairing} = $poTrustFn }
Check 'P-pair-paired-at-once: a trusted pairing the watcher pairs inside the op is paired true, sent true, trusted true' ($poP.ok -and $poP.sent -and $poP.trusted -and $poP.paired -eq $true) (& $poJson $poP)
# a watcher that will not start
& $poJoin
$null = Set-ChatqNotifyConfig @{ TrustJoin = 'off' }
$poAliveFn = ${function:Test-ChatqWatcherAlive}
$poStartFn = ${function:Start-ChatqWatcherProcess}
${function:Test-ChatqWatcherAlive} = { $false }
${function:Start-ChatqWatcherProcess} = { Write-Host '  cannot start the watcher: no powershell here apikey=WATCHKEY1' -ForegroundColor Yellow; $null }
$env:CHATQ_WATCHER = '0'
try { $poQ = & $poOp @{ op = 'pairqr' }; $poP2 = & $poOp @{ op = 'pair' } }
finally { ${function:Test-ChatqWatcherAlive} = $poAliveFn; ${function:Start-ChatqWatcherProcess} = $poStartFn; $env:CHATQ_WATCHER = $poWas.Watcher }
Check 'P-pair-reports-a-failed-watcher-start: the line Write-Host said is the watcher field, scrubbed, for pairqr and for pair; the op still succeeds' ($poQ.ok -and $poQ.watcher -like 'no powershell here*' -and $poQ.watcher -notlike '*WATCHKEY1*' -and
    $poP2.ok -and $poP2.sent -and $poP2.watcher -like 'no powershell here*' -and $poP2.watcher -notlike '*WATCHKEY1*') "$(& $poJson $poQ) $(& $poJson $poP2)"

# --- pairqr ------------------------------------------------------------------------------------------
& $poJoin
$null = Set-ChatqNotifyConfig @{ TrustJoin = 'off' }
$poPlan = Get-ChatqPairQrPlan (Get-ChatqConfig)
$poQ = & $poOp @{ op = 'pairqr' }
$poQt = & $poJson $poQ
$poRows = @($poQ.qr.rows)
Check 'P-pairqr-returns-rows-not-link: the version of the plan, size*size modules as 0/1 rows, until, and no link anywhere in the answer' ($poQ.ok -and $poQ.qr.version -eq $poPlan.Version -and $poQ.qr.size -eq $poPlan.Version * 4 + 17 -and $poRows.Count -eq $poQ.qr.size -and
    -not @($poRows | Where-Object { $_ -notmatch '^[01]+$' -or $_.Length -ne $poQ.qr.size }).Count -and $poQ.until -and $poQt -notlike '*#v=*' -and $poQt -notlike '*chatq2*' -and $poQt -notlike '*"link"*' -and (Get-ChatqReplyConfig).PairQr) "$($poQ.code) $($poQ.error) v$($poQ.qr.version)"
$script:PoQrVersion = [int]$poQ.qr.version
& $poJoin
$null = Set-ChatqNotifyConfig @{ ReplyPage = 'https://pages.example/' + ('x' * 900) }
$poCfgBefore = Read-TestFile $script:ChatqConfigPath
$poQ = & $poOp @{ op = 'pairqr' }
Check 'P-pairqr-too-long-changes-nothing: a link past the biggest QR is qr-too-long, config.json is as it was and no pairing was started' (-not $poQ.ok -and $poQ.code -eq 'qr-too-long' -and (Read-TestFile $script:ChatqConfigPath) -eq $poCfgBefore -and -not (Get-ChatqConfig).reply.PSObject.Properties['pairing']) "$($poQ.code) $($poQ.error)"

# --- confirm, forget, cancel -------------------------------------------------------------------------
& $poJoin
$null = Set-ChatqNotifyConfig @{ TrustJoin = 'off' }
$poC1 = & $poOp @{ op = 'confirm'; id = 'abcd' }
$poC2 = & $poOp @{ op = 'confirm'; id = '' }
$poP = & $poOp @{ op = 'pair' }
$poPj = Get-JoinPush $script:PoJoins[$script:PoJoins.Count - 1]
$poC3 = & $poOp @{ op = 'confirm'; id = 'nosuchid' }
$script:PhFeed = (([ordered]@{ id = 'poc1'; time = 1; event = 'message'; topic = 't'; message = (New-PhPairMessage $poPj.F (New-ChatqRandomBytes 32) 'Test phone') } | ConvertTo-Json -Compress))
$null = Invoke-ChatqReplyPoll -Force
$poRd = & $poOp @{ op = 'read' }
Check 'P-confirm-codes: no pairing is no-pairing, no id is bad-code, an answer that is not there is no-answer; the answer that came shows in read with its code and an ISO time' (
    $poC1.code -eq 'no-pairing' -and $poC2.code -eq 'bad-code' -and $poC3.code -eq 'no-answer' -and @($poRd.reply.candidates).Count -eq 1 -and $poRd.reply.candidates[0].code -match '^\d{3} \d{3}$' -and
    $poRd.reply.candidates[0].at -match 'Z$|[+-]\d\d:\d\d$' -and $poRd.reply.candidates[0].label -eq 'Test phone' -and $poRd.reply.until) "$($poC1.code) $($poC2.code) $($poC3.code) $(& $poJson $poRd.reply)"
$poC4 = & $poOp @{ op = 'confirm'; id = [string]$poRd.reply.candidates[0].id }
Check 'P-confirm: the answer chosen pairs the phone, its label comes back and the push to say so is sent' ($poC4.ok -and $poC4.label -eq 'Test phone' -and $poC4.sent -eq $true -and (Get-ChatqReplyConfig).Paired) "$($poC4.code) $($poC4.error)"
$poF1 = & $poOp @{ op = 'forget' }
$poF2 = & $poOp @{ op = 'forget' }
Check 'forget op: Was true for the phone paired, false the second time, no error' ($poF1.ok -and $poF1.was -eq $true -and $poF2.ok -and $poF2.was -eq $false -and -not (Get-ChatqReplyConfig).Paired) "$($poF1.code) $(& $poJson $poF2)"
$null = & $poOp @{ op = 'pair' }
$poK1 = & $poOp @{ op = 'cancel' }
$poK2 = & $poOp @{ op = 'cancel' }
Check 'cancel op: Was true for the pairing that waited, false the second time, the pairing gone from config.json' ($poK1.ok -and $poK1.was -eq $true -and $poK2.ok -and $poK2.was -eq $false -and -not (Get-ChatqConfig).reply.PSObject.Properties['pairing']) "$($poK1.code) $(& $poJson $poK2)"

# --- messages and their codes -------------------------------------------------------------------------------
& $poFresh
$poMsg = { param($Args1) @(Get-ChatqPhoneSetupOpMessages @((Set-ChatqNotifyConfig $Args1).Messages) { param($t) $t }) }
$poMc = @(& $poMsg @{ Reply = 'on' }) + @(& $poMsg @{ CommandLinks = 'on' })
& $poFresh
$poMc2 = @(& $poMsg @{ Permit = 'on' })
# a phone that is paired with replies off: paired as above, then -Reply off keeps it paired
& $poJoin
$null = Set-ChatqNotifyConfig @{ Reply = 'on'; TrustJoin = 'on' }
${function:Confirm-ChatqTrustedPairing} = {
    $c = Get-ChatqConfig
    Set-ChatqProp $c.reply 'key' ([pscustomobject](Protect-ChatqSecret (ConvertTo-ChatqB64Url (New-ChatqRandomBytes 32))))
    Save-ChatqConfig $c
}
try { $null = & $poOp @{ op = 'pair' } }
finally { ${function:Confirm-ChatqTrustedPairing} = $poTrustFn }
$null = Set-ChatqNotifyConfig @{ Reply = 'off' }
$poMc3 = @(& $poMsg @{ Permit = 'on' })
& $poFresh
$poMc4 = @(& $poMsg @{ Say = @('done') })
$poCodes = @($poMc + $poMc2 + $poMc3 + $poMc4 | Where-Object { $_.code } | ForEach-Object { $_.code })
Check 'P-messages-coded: reply-no-channel, links-no-command, permit-no-pair, permit-reply-off and say-no-join ride on their warn messages, text unchanged' ($poCodes -contains 'reply-no-channel' -and $poCodes -contains 'links-no-command' -and $poCodes -contains 'permit-no-pair' -and
    $poCodes -contains 'permit-reply-off' -and $poCodes -contains 'say-no-join' -and @($poMc + $poMc2 + $poMc3 + $poMc4 | Where-Object { $_.code }).Count -eq @($poMc + $poMc2 + $poMc3 + $poMc4 | Where-Object { $_.tone -eq 'warn' -and $_.code }).Count -and
    (@($poMc | Where-Object { $_.code -eq 'reply-no-channel' })[0].text -eq 'a reply needs an alert to tap - set up Join first (chatnotify -Setup, or -ApiKey)')) ($poCodes -join ',')
# the question hook's messages: the installer is not run here, its words are put in by a stand-in
$poAskFn = ${function:Set-ChatqAskChanges}
${function:Set-ChatqAskChanges} = {
    param($Changes)
    @([pscustomobject]@{ Text = 'no phone is paired - the questions only show at the PC (chatnotify -Pair)'; Color = 'Yellow'; Code = 'ask-no-pair' },
        [pscustomobject]@{ Text = 'questions from the phone off, but the plugin still holds the question hook - x; chatnotify -Ask off again'; Color = 'Yellow'; Code = 'ask-hook-kept' },
        [pscustomobject]@{ Text = 'plain'; Color = 'DarkGray' })
}
try { & $poJoin; $poA = & $poOp @{ op = 'ask'; on = $true } }
finally { ${function:Set-ChatqAskChanges} = $poAskFn }
Check 'P-ask-messages-coded: the ask op hands the hook''s messages out as text, tone and code, null where there is none, and says the file''s ask.on' ($poA.ok -and @($poA.messages).Count -ge 3 -and (@($poA.messages | Where-Object { $_.code -eq 'ask-no-pair' -and $_.tone -eq 'warn' }).Count -eq 1) -and
    (@($poA.messages | Where-Object { $_.code -eq 'ask-hook-kept' }).Count -eq 1) -and (@($poA.messages | Where-Object { $_.text -eq 'plain' -and $_.tone -eq 'dim' -and $null -eq $_.code }).Count -eq 1) -and $poA.on -is [bool]) (& $poJson $poA)
$poE1 = & $poOp @{ op = 'nosuch' }
$poE2 = & $poOp $null
Check 'an op that is not one, and no input at all, are fault results and never throw' (-not $poE1.ok -and $poE1.code -eq 'fault' -and -not $poE2.ok -and $poE2.code -eq 'fault') "$($poE1.code) $($poE2.code)"
# a refusal's Error is a short word; the Yellow message beside it is for the log (4.5)
& $poJoin
$poR = & $poOp @{ op = 'read' }
$poW = & $poForm $poR 'aaaa1111'; $poF8 = & $poForm $poR 'aaaa1111'; $poF8.tunnel = 'not a name!'
$poS = & $poSave $poF8 $poW
$poLogT = Read-TestFile (Join-Path $script:ChatqLogDir 'phone-setup.log')
Check 'P-refused-logs-the-message: a bad tunnel name is refused with its short word, the message comes back in messages and is in the log line after it' (-not $poS.ok -and $poS.code -ceq 'refused' -and $poS.error -ceq 'bad tunnel name' -and @($poS.messages | Where-Object { $_.tone -eq 'warn' }).Count -eq 1 -and
    $poLogT -like "*save: refused - bad tunnel name (-Tunnel takes the tunnel's name*not 'not a name!')*") "$($poS.code) $($poS.error) $poLogT"
$poF9 = & $poForm $poR 'aaaa1111'; $poF9.relay = 'http://relay.example'
$poS = & $poSave $poF9 $poW
Check 'P-refused-relay: a relay that is not https is refused with the short word bad relay and one warn message' (-not $poS.ok -and $poS.code -ceq 'refused' -and $poS.error -ceq 'bad relay' -and @($poS.messages | Where-Object { $_.tone -eq 'warn' }).Count -eq 1) "$($poS.code) $($poS.error)"
$poLog = Read-TestFile (Join-Path $script:ChatqLogDir 'phone-setup.log')
Check 'every ok:false is one line in phone-setup.log: "<op>: <code> - <error>"' ($poLog -like '*save: need-device - Tick at least one device.*' -and $poLog -like '*nosuch: fault - no such op: nosuch*' -and $poLog -like '*pairqr: qr-too-long - *') $poLog

# --- the entry script, in a process of its own ----------------------------------------------------------------
& $poFresh
$null = Set-ChatqNotifyConfig @{ ApiKey = $poKey; Device = 'aaaa1111' }
$poExe = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$poEntry = Join-Path $sb 'tool\src\phone-setup-ops.ps1'
$poRun = {
    param([string]$Script, [byte[]]$Stdin, [switch]$NoWatcherEnv)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $poExe
    $psi.Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$Script`""
    $psi.UseShellExecute = $false; $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.CreateNoWindow = $true
    if ($NoWatcherEnv) { [void]$psi.EnvironmentVariables.Remove('CHATQ_WATCHER') } else { $psi.EnvironmentVariables['CHATQ_WATCHER'] = '1' }
    $p = [System.Diagnostics.Process]::Start($psi)
    $so = $p.StandardOutput.BaseStream
    $mem = New-Object System.IO.MemoryStream
    $errTask = $p.StandardError.ReadToEndAsync()
    $p.StandardInput.BaseStream.Write($Stdin, 0, $Stdin.Length); $p.StandardInput.BaseStream.Close()
    $so.CopyTo($mem)
    [void]$p.WaitForExit(30000)
    [pscustomobject]@{ Out = [System.Text.UTF8Encoding]::new($false).GetString($mem.ToArray()); Exit = $p.ExitCode; Err = $errTask.Result }
}
$poHangul = U '\uD55C\uAE00-tunnel'
$poSw = [System.Diagnostics.Stopwatch]::StartNew()
$poRd = & $poRun $poEntry ([System.Text.UTF8Encoding]::new($false).GetBytes('{"op":"read"}'))
$poSw.Stop(); $script:PoReadCold = $poSw.ElapsedMilliseconds
$poSw.Restart()
$poRd2 = & $poRun $poEntry ([System.Text.UTF8Encoding]::new($false).GetBytes('{"op":"read"}'))
$poSw.Stop(); $script:PoReadWarm = $poSw.ElapsedMilliseconds
$poJ = try { $poRd.Out | ConvertFrom-Json } catch { $null }
Check 'P-entry-output-is-one-line: one compact JSON line, exit 0, nothing on stderr, no BOM, read answers with the file''s Join key flag' ($poRd.Exit -eq 0 -and ($poRd.Out.TrimEnd("`r", "`n") -split "`n").Count -eq 1 -and -not $poRd.Err -and $poJ.ok -and $poJ.form.hasKey -eq $true -and
    $poRd.Out[0] -eq '{' -and $poRd.Out -notlike "*$poKey*") "exit $($poRd.Exit) err $($poRd.Err) out $($poRd.Out)"
$poCfgEntry = Join-Path $sb 'tool\data\config.json'
$poEntryRead = & $poRun $poEntry ([System.Text.UTF8Encoding]::new($false).GetBytes('{"op":"read"}'))
$poRdForm = ($poEntryRead.Out | ConvertFrom-Json)
# a ticked device named in Hangul: the change set saves the name as join.deviceName, which
# comes back only if the entry script read its stdin as UTF-8, not as the OEM code page
$poHanForm = $poRdForm.form | ConvertTo-Json -Depth 8 | ConvertFrom-Json
$poHanForm.devices = @($poHanForm.devices | ForEach-Object { $_ | Add-Member -NotePropertyName ticked -NotePropertyValue ($_.id -eq 'aaaa1111') -Force -PassThru })
@($poHanForm.devices | Where-Object { $_.id -eq 'aaaa1111' })[0].name = $poHangul
$poSaveForm = [ordered]@{ op = 'save'; form = $poHanForm; was = $poRdForm.form; pair = $false; quiet = $false }
$poSv = & $poRun $poEntry ([System.Text.UTF8Encoding]::new($false).GetBytes(($poSaveForm | ConvertTo-Json -Depth 8 -Compress)))
$poSvJ = try { $poSv.Out | ConvertFrom-Json } catch { $null }
$poHan = [string](Get-ChatqConfig).join.deviceName
Check 'P-entry-reads-utf8-stdin: a Hangul device name sent as UTF-8 is saved whole - config.json has it byte for byte, not the OEM code page''s garbage' ($poSv.Exit -eq 0 -and $poSvJ -and $poSvJ.ok -and $poHan -ceq $poHangul) "exit $($poSv.Exit) out $($poSv.Out) saved [$poHan]"
# a watcher that will not start, in a process of its own: the stand-in loader loads the real
# one, then puts a Start-ChatqWatcherProcess in front that says what the real one says
$poStub = Join-Path $sb 'phone-setup-ops-stub'
$null = New-Item -ItemType Directory -Path (Join-Path $poStub 'src') -Force
Copy-Item -LiteralPath $poEntry -Destination (Join-Path $poStub 'src') -Force
[System.IO.File]::WriteAllText((Join-Path $poStub 'Chat-Session-Agent-Mk5.ps1'), ". '$(Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')'`r`n" +
    "function Test-ChatqWatcherAlive { `$false }`r`n" +
    "function Start-ChatqWatcherProcess { Write-Host '  cannot start the watcher: stand-in apikey=WATCHKEY2' -ForegroundColor Yellow; `$false }`r`n" +
    "`$script:ChatqJoinSeam = { param(`$u) `$null }`r`n", $utf8)
$null = Set-ChatqNotifyConfig @{ TrustJoin = 'off' }
$poW1 = @{}
foreach ($poOpName in 'pair', 'pairqr') {
    $poX = & $poRun (Join-Path $poStub 'src\phone-setup-ops.ps1') ([System.Text.UTF8Encoding]::new($false).GetBytes("{`"op`":`"$poOpName`"}")) -NoWatcherEnv
    $poW1[$poOpName] = [pscustomobject]@{ Run = $poX; Json = $(try { $poX.Out | ConvertFrom-Json } catch { $null }) }
}
$poBadW = @($poW1.Keys | Where-Object { $x = $poW1[$_]; -not ($x.Run.Exit -eq 0 -and ($x.Run.Out.TrimEnd("`r", "`n") -split "`n").Count -eq 1 -and -not $x.Run.Err -and $x.Json.ok -and $x.Json.watcher -like 'stand-in*' -and $x.Run.Out -notlike '*WATCHKEY2*') })
Check 'P-entry-output-is-one-line (watcher start fails): pair and pairqr through the real entry script, the host line not on stdout - one JSON line, the line in the watcher field, scrubbed' (-not $poBadW.Count) (($poBadW | ForEach-Object { "$_ : $($poW1[$_].Run.Out) $($poW1[$_].Run.Err)" }) -join ' | ')
Remove-Item -LiteralPath $poStub -Recurse -Force -EA SilentlyContinue
$poBroken = Join-Path $sb 'phone-setup-ops-broken'
$null = New-Item -ItemType Directory -Path (Join-Path $poBroken 'src') -Force
Copy-Item -LiteralPath $poEntry -Destination (Join-Path $poBroken 'src') -Force
[System.IO.File]::WriteAllText((Join-Path $poBroken 'Chat-Session-Agent-Mk5.ps1'), 'throw "stand-in load failure"', $utf8)
$poLd = & $poRun (Join-Path $poBroken 'src\phone-setup-ops.ps1') ([System.Text.UTF8Encoding]::new($false).GetBytes('{"op":"read"}'))
$poBrokenLog = Read-TestFile (Join-Path $poBroken 'data\logs\phone-setup.log')
Check 'P-entry-load-failure-exits-3: a loader that throws is exit 3, nothing on stdout, and "ops: load failed - <why>" in the log' ($poLd.Exit -eq 3 -and -not $poLd.Out.Trim() -and $poBrokenLog -like '*ops: load failed - stand-in load failure*') "exit $($poLd.Exit) out $($poLd.Out) log $poBrokenLog"
Remove-Item -LiteralPath $poBroken -Recurse -Force -EA SilentlyContinue

# --- starting the window (docs/settings-window-spec.md 3.7) -----------------------------------------
if ($script:ChatqIsWindows) {
    # Start-ChatqPhoneSetup through its spawn seam: a launch is recorded, a process is a real cmd that ends with a code
    $poKWas = @{ Spawn = $script:ChatqPhoneSetupSpawn; Wait = $script:ChatqPhoneSetupWaitSec; Env = $env:CHATQ_PHONE; Exe = (Get-Command Get-ChatOverlayPanelExe -CommandType Function).ScriptBlock }
    $script:PoKExe = 'C:\x\chatq-overlay.exe'
    Set-Item -Path function:script:Get-ChatOverlayPanelExe -Value { $script:PoKExe }
    $script:ChatqPhoneSetupWaitSec = 2
    $script:PoKSeen = [System.Collections.Generic.List[string]]::new()
    $script:PoKExit = $null
    $script:PoKThrows = $false
    $script:PoKLock = $null
    $script:PoKLocks = $true
    $script:PoKNote = $null
    $script:ChatqPhoneSetupSpawn = {
        param($l)
        $script:PoKSeen.Add("$($l.Exe) $($l.Args -join ' ')".Trim())
        if ($script:PoKThrows) { throw 'Access is denied.' }
        if ($script:PoKNote) { Write-ChatqPhoneSetupLog $script:PoKNote }
        if ($null -ne $script:PoKExit) { return (Start-Process -FilePath cmd.exe -ArgumentList "/c exit $($script:PoKExit)" -WindowStyle Hidden -PassThru) }
        # the window: up at once (it takes the lock), or never
        if ($script:PoKLocks) { $script:PoKLock = Open-ChatqPhoneSetupLock }
        return $null
    }
    $poKRun = {
        param([string]$Phone)
        $script:PoKSeen.Clear()
        Remove-Item -LiteralPath (Join-Path $script:ChatqLogDir 'phone-setup.log') -Force -EA SilentlyContinue
        $setupWas = Read-TestFile (Join-Path $script:ChatqLogDir 'setup.log')
        $env:CHATQ_PHONE = $Phone
        try { $out = (Start-ChatqPhoneSetup *>&1 | ForEach-Object { "$_" }) -join "`n" }
        finally { if ($script:PoKLock) { $script:PoKLock.Dispose(); $script:PoKLock = $null } }
        $log = "$(Read-TestFile (Join-Path $script:ChatqLogDir 'phone-setup.log'))"
        if ("$(Read-TestFile (Join-Path $script:ChatqLogDir 'setup.log'))" -ne "$setupWas") { $log += ' [setup.log written]' }
        [pscustomobject]@{ Out = $out; Seen = @($script:PoKSeen); Log = $log }
    }
    $poKRoot = Split-Path -Parent $script:ChatqData
    $poKU = & $poKRun ''
    Check 'P-start: the exe starts with --settings phone and the data folder''s parent quoted as --root, and says the line the extension reads, logging nothing' ($poKU.Seen.Count -eq 1 -and $poKU.Seen[0] -eq "C:\x\chatq-overlay.exe --settings phone --root `"$poKRoot`"" -and $poKU.Out -like '*phone setup opens in its own window*' -and -not $poKU.Log) "$($poKU.Seen -join ' | ') / $($poKU.Out) / $($poKU.Log)"
    $poKF = & $poKRun 'wpf'
    Check 'P-start: a leftover CHATQ_PHONE=wpf (or any value) is not read since M9: the same one start of the exe, the same line' ($poKF.Seen.Count -eq 1 -and $poKF.Seen[0] -like '*chatq-overlay.exe --settings phone *' -and $poKF.Out -like '*phone setup opens in its own window*' -and -not $poKF.Log) "$($poKF.Seen -join ' | ') / $($poKF.Out) / $($poKF.Log)"
    $script:PoKLock = Open-ChatqPhoneSetupLock
    $script:PoKLocks = $false
    $poKH = & $poKRun ''
    $script:PoKLocks = $true
    Check 'P-start: window.up held at the first look still starts the exe once, so the open window turns to Phone alerts, and says "already open - brought back"' ($poKH.Seen.Count -eq 1 -and $poKH.Seen[0] -like '*chatq-overlay.exe --settings phone *' -and $poKH.Out -like '*phone setup is already open - brought back*' -and -not $poKH.Log) "$($poKH.Seen -join ' | ') / $($poKH.Out) / $($poKH.Log)"
    $script:PoKExe = ''
    $poKM = & $poKRun ''
    $script:PoKExe = 'C:\x\chatq-overlay.exe'
    Check 'P-start: no exe (a zip install without it) starts nothing and says "chatq-overlay.exe is missing" with the chatnotify pointer, logging nothing' ($poKM.Seen.Count -eq 0 -and $poKM.Out -like '*phone setup did not open: chatq-overlay.exe is missing - chatnotify -? lists the same settings as switches*' -and -not $poKM.Log) "$($poKM.Seen -join ' | ') / $($poKM.Out) / $($poKM.Log)"
    $script:PoKThrows = $true
    $poKT = & $poKRun ''
    $script:PoKThrows = $false
    Check 'P-start: a start that throws says so once with the reason and tries nothing else, logging nothing' ($poKT.Seen.Count -eq 1 -and $poKT.Out -like '*cannot open phone setup: Access is denied. - chatnotify -? lists the same settings as switches*' -and $poKT.Out -notlike '*opens in its own window*' -and -not $poKT.Log) "$($poKT.Seen -join ' | ') / $($poKT.Out) / $($poKT.Log)"
    $script:PoKExit = 0
    $poK0 = & $poKRun ''
    $script:PoKExit = 69
    $poK69 = & $poKRun ''
    $script:PoKExit = 1
    $poK1 = & $poKRun ''
    Check 'P-start: a process that ends 0 before the lock handed the ask to a window still starting: "already open"' ($poK0.Seen.Count -eq 1 -and $poK0.Out -like '*phone setup is already open*' -and $poK0.Out -notlike '*brought back*' -and -not $poK0.Log) "$($poK0.Seen -join ' | ') / $($poK0.Out) / $($poK0.Log)"
    Check 'P-start: a process that ends with 69 starts nothing more, says it could not make its window and names setup.log, logging nothing' ($poK69.Seen.Count -eq 1 -and $poK69.Out -like '*phone setup did not open: it could not make its window (exit 69) - data/logs/setup.log says why; chatnotify -? lists the same settings as switches*' -and $poK69.Out -notlike '*opens in its own window*' -and -not $poK69.Log) "$($poK69.Seen -join ' | ') / $($poK69.Log) / $($poK69.Out)"
    Check 'P-start: any other exit says the process ended with it, not the 69 line' ($poK1.Seen.Count -eq 1 -and $poK1.Out -like '*phone setup did not open - its process ended (exit 1) - data/logs/setup.log may say why*' -and -not $poK1.Log) "$($poK1.Seen -join ' | ') / $($poK1.Out) / $($poK1.Log)"
    $script:PoKExit = $null
    $script:PoKLocks = $false; $script:ChatqPhoneSetupWaitSec = 1
    $script:PoKNote = 'stand-in window: no display'
    $poKN = & $poKRun ''
    $script:PoKNote = $null; $script:PoKLocks = $true; $script:ChatqPhoneSetupWaitSec = 2
    Check 'P-start: a window that never takes the lock says "still starting", and no log line is read back into the answer' ($poKN.Out -like '*phone setup is still starting - if no window comes, data/logs/setup.log says why*' -and $poKN.Out -notlike '*no display*') "$($poKN.Out) / $($poKN.Log)"
    $env:CHATQ_PHONE = $poKWas.Env
    $script:ChatqPhoneSetupSpawn = $poKWas.Spawn; $script:ChatqPhoneSetupWaitSec = $poKWas.Wait
    Set-Item -Path function:script:Get-ChatOverlayPanelExe -Value $poKWas.Exe
}
Write-Host "  note  entry read: cold $($script:PoReadCold) ms, warm $($script:PoReadWarm) ms; pairing QR version $($script:PoQrVersion)" -ForegroundColor DarkGray

# --- put back -----------------------------------------------------------------------------------------------
Restore-TestFile $script:ChatqConfigPath $poCfgWas
Restore-TestFile $script:ChatqReplyPath $poRepWas
Restore-TestFile (Join-Path $script:ChatqLogDir 'phone-setup.log') $poLogWas
$script:ChatqJoinSeam = $poWas.Join; $script:ChatqReplyPollSeam = $poWas.Poll; $script:ChatqJoinDevicesSeam = $poWas.Devices; $script:ChatqSpawn = $poWas.Spawn
