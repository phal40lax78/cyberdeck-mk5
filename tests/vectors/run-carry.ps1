# tests/vectors/run-carry.ps1: native/vectors/run-carry.json.
# What a queued Claude run carries of its chat's
# session-only settings (Ultracode, an effort level) and what it took, as the
# transcript and the settings files say it - src/queue.ps1 (Get-ChatqRunCarry,
# Get-ChatqRunRules, Get-ChatqRunTook, Confirm-ChatqRunCarry,
# Format-ChatqUltracodeHeld, Format-ChatqRunCarry, Test-ChatqFreshChat) over
# the transcript reader of src/chatrm.ps1 (Get-ChatSessionSettings,
# Get-ChatSessionRecord, Read-ChatEffortSay, Read-ChatJsonText,
# ConvertFrom-ChatIsoTime). Kinds, on input.kind:
#
#   say      Read-ChatEffortSay over input.text and input.version, or over
#            says of tests/fixtures/session-vector.json (input.say, its index).
#            {ultracode, level, effort}.
#   time     ConvertFrom-ChatIsoTime over input.text: {ms}, null for NaN.
#   jsontext Read-ChatJsonText over input.token: {text}.
#   record   Get-ChatSessionRecord over input.line, a transcript line as
#            Latin-1 text (one char a byte): {rec}, null or {k, ...}.
#   records  the same over each line of a transcript (below): {recs}.
#   settings Get-ChatSessionSettings over a transcript, read whole and read
#            777 bytes at a time (the two must agree, else the generator
#            throws): {ultracode, effort}, each null where it does not say.
#   took     Get-ChatqRunTook over a transcript, from the byte where input.
#            fromLine lines end (or input.from) and input.budget: {ultracode,
#            effort}.
#   rules    Get-ChatqRunRules over a job and the settings files under its
#            folders: {workflow, workflowIn, effortEnv}.
#   carry    Get-ChatqRunCarry over a job, its transcript and settings files,
#            with CLAUDE_CODE_EFFORT_LEVEL as input.effortEnv has it (null for
#            unset): {ultracode, effort, held, heldBy, ruleIn}.
#   held     Format-ChatqUltracodeHeld over input.carry: {text}.
#   words    Format-ChatqRunCarry over input.job: {text}.
#   confirm  Confirm-ChatqRunCarry over input.job and input.took (null for
#            none): {text, job}, the job as it is left.
#
# A transcript is input.lines (or a fixture case of tests/fixtures/session-
# vector.json, input.fixture, with its pad), each '@PAD@' filled with input.pad
# x's, joined with a newline after each, input.tail added whole after the last
# (a half-written line), written as Latin-1 (one byte a char). The kinds that
# read files (rules, carry) take input.files - each {rel, text} or {rel, lines,
# pad} or {rel, fixture} - under a folder of the case's own, and input.paths,
# the job's own path, cwd and home as names in it. The user's home is stood in
# for: Get-ChatqHomeDir answers the case's home/.claude, the one thing a case
# does not take from this PC. No PowerShell throws for a case.

$script:NvCarryT = $null
$script:NvCarryN = 0
$script:NvCarryFx = $null
$script:NvCarryLatin = [System.Text.Encoding]::GetEncoding(28591)
$script:NvCarryEnvName = 'CLAUDE_CODE_EFFORT_LEVEL'

# --- lines ------------------------------------------------------------------------
function Get-NvCarryFixture {
    if ($null -eq $script:NvCarryFx) {
        $p = Join-Path (Join-Path $here 'fixtures') 'session-vector.json'
        $script:NvCarryFx = [IO.File]::ReadAllText($p, $script:NvUtf8) | ConvertFrom-Json
    }
    return $script:NvCarryFx
}

function Get-NvCarryAt {
    $script:NvCarryT = $script:NvCarryT.AddSeconds(1)
    return $script:NvCarryT.ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", $script:NvInv)
}

function New-NvCarryId {
    $script:NvCarryN++
    return ('00000000-0000-4000-8000-{0:D12}' -f $script:NvCarryN)
}

function New-NvCarryLine($Head, [string]$Ep = 'claude-vscode') {
    # a record as Claude Code writes it: its own keys, then the common tail
    $o = [ordered]@{}
    foreach ($k in @($Head.Keys)) { $o[$k] = $Head[$k] }
    $o['userType'] = 'external'
    if ($Ep) { $o['entrypoint'] = $Ep }
    $o['cwd'] = 'C:\work'; $o['sessionId'] = 's'; $o['version'] = '2.1.284'; $o['gitBranch'] = 'main'
    return (ConvertTo-NvJson $o -Compress)
}

function New-NvCarryHuman([string]$Text = 'a', [string]$Ep = 'claude-vscode') {
    return (New-NvCarryLine ([ordered]@{ parentUuid = (New-NvCarryId); isSidechain = $false; promptId = (New-NvCarryId); type = 'user'
                message = [ordered]@{ role = 'user'; content = $Text }; uuid = (New-NvCarryId); timestamp = (Get-NvCarryAt)
                permissionMode = 'auto'; origin = [ordered]@{ kind = 'human' }; promptSource = 'sdk'; turnOrigin = 'human' }) $Ep)
}

function New-NvCarryNotice([string]$Way, [string]$Ep = 'claude-vscode') {
    return (New-NvCarryLine ([ordered]@{ parentUuid = (New-NvCarryId); isSidechain = $false
                attachment = [ordered]@{ type = "ultra_effort_$Way"; reminderType = 'full' }; type = 'attachment'; uuid = (New-NvCarryId); timestamp = (Get-NvCarryAt) }) $Ep)
}

function New-NvCarryAsst($Effort, [string]$Ep = 'claude-vscode', [bool]$Side = $false) {
    $o = [ordered]@{ parentUuid = (New-NvCarryId); isSidechain = $Side
        message = [ordered]@{ model = 'claude-opus-5-5'; id = 'msg_1'; type = 'message'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'done' }); stop_reason = 'end_turn' }
        requestId = 'req_1'; type = 'assistant'; uuid = (New-NvCarryId); timestamp = (Get-NvCarryAt) }
    if ($null -ne $Effort) { $o['effort'] = $Effort; $o['perTurnEffort'] = $Effort }
    return (New-NvCarryLine $o $Ep)
}

function New-NvCarryCompact {
    return (New-NvCarryLine ([ordered]@{ parentUuid = $null; logicalParentUuid = (New-NvCarryId); isSidechain = $false; type = 'system'; subtype = 'compact_boundary'
                content = 'Conversation compacted'; isMeta = $false; timestamp = (Get-NvCarryAt); uuid = (New-NvCarryId); level = 'info'
                compactMetadata = [ordered]@{ trigger = 'manual'; preTokens = 180000; durationMs = 60000 } }))
}

function New-NvCarrySay([string]$Say, $Command = $null) {
    $o = [ordered]@{ parentUuid = (New-NvCarryId); isSidechain = $false; type = 'system'; subtype = 'local_command'
        content = "<local-command-stdout>$Say</local-command-stdout>"; level = 'info'; timestamp = (Get-NvCarryAt); uuid = (New-NvCarryId); isMeta = $false }
    if ($null -ne $Command) { $o['commandRun'] = [ordered]@{ command = $Command; args = '' } }
    return (New-NvCarryLine $o)
}

function New-NvCarryResult([string]$Text = '@PAD@') {
    # a tool's result: a user record that is no prompt
    return (New-NvCarryLine ([ordered]@{ parentUuid = (New-NvCarryId); isSidechain = $false; promptId = (New-NvCarryId); type = 'user'
                message = [ordered]@{ role = 'user'; content = @([ordered]@{ tool_use_id = 'toolu_1'; type = 'tool_result'; content = $Text }) }
                uuid = (New-NvCarryId); timestamp = (Get-NvCarryAt); toolUseResult = [ordered]@{ stdout = $Text; stderr = ''; interrupted = $false } }))
}

# a run as claude -p writes it: its prompt, its own notice, its turn
function Get-NvCarryRun($Way, $Effort, [string]$Ep = 'sdk-cli') {
    $r = @((New-NvCarryHuman 'Continue from where you left off.' $Ep))
    if ($Way) { $r += (New-NvCarryNotice $Way $Ep) }
    $r += (New-NvCarryAsst $Effort $Ep)
    return $r
}

# --- cases ------------------------------------------------------------------------
function New-NvCarryCase {
    param([string]$Kind, [string]$Name, $Over = $null)
    $in = [ordered]@{ kind = $Kind }
    if ($Over) { foreach ($k in $Over.Keys) { $in[$k] = $Over[$k] } }
    return [ordered]@{ name = "${Kind}: $Name"; input = $in }
}

function New-NvCarryJob($More) {
    $j = [ordered]@{ provider = 'claude'; kind = 'resume'; path = $null; cwd = $null }
    if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
    return $j
}

function New-NvCarryFile([string]$Rel, $Lines = $null, [int]$Pad = 0, $Text = $null, $Fixture = $null) {
    $f = [ordered]@{ rel = $Rel }
    if ($null -ne $Text) { $f['text'] = [string]$Text }
    elseif ($null -ne $Fixture) { $f['fixture'] = [string]$Fixture }
    else { $f['lines'] = @($Lines) }
    if ($Pad) { $f['pad'] = $Pad }
    return $f
}

function New-NvCarrySettings([string]$Rel, $Obj) {
    return (New-NvCarryFile $Rel -Text $(if ($Obj -is [string]) { $Obj } else { ConvertTo-NvJson $Obj -Compress }))
}

# --- answers ----------------------------------------------------------------------
function Get-NvCarryLines($In) {
    # a transcript's lines, '@PAD@' filled
    $pad = 0
    if (Get-NvHas $In 'fixture') {
        $c = @((Get-NvCarryFixture).cases | Where-Object { $_.name -ceq [string]$In.fixture })
        if ($c.Count -ne 1) { throw "no fixture case '$($In.fixture)'" }
        $ls = @($c[0].lines | ForEach-Object { [string]$_ })
        if ($c[0].PSObject.Properties['pad'] -and $c[0].pad) { $pad = [int]$c[0].pad }
    }
    else { $ls = @($In.lines | ForEach-Object { [string]$_ }) }
    if ((Get-NvHas $In 'pad') -and $In.pad) { $pad = [int]$In.pad }
    if ($pad) { $x = 'x' * $pad; $ls = @($ls | ForEach-Object { $_.Replace('@PAD@', $x) }) }
    return , $ls
}

function Get-NvCarryText($In) {
    $ls = Get-NvCarryLines $In
    $t = ($ls -join "`n") + "`n"
    if ($ls.Count -eq 0) { $t = '' }
    if (Get-NvHas $In 'tail') { $t += [string]$In.tail }
    return $t
}

function Write-NvCarryBytes([string]$Path, [string]$Text) {
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Path) -Force
    [IO.File]::WriteAllBytes($Path, $script:NvCarryLatin.GetBytes($Text))
}

function Write-NvCarryFiles($In, [string]$Dir) {
    foreach ($f in @($In.files)) {
        $p = Join-Path $Dir ([string]$f.rel)
        if (Get-NvHas $f 'text') { Write-NvCarryBytes $p ([string]$f.text); continue }
        Write-NvCarryBytes $p (Get-NvCarryText $f)
    }
}

function Get-NvCarryJob($In, [string]$Dir) {
    $j = [ordered]@{}
    foreach ($p in @($In.job.PSObject.Properties)) { $j[$p.Name] = $p.Value }
    if (Get-NvHas $In 'paths') {
        foreach ($p in @($In.paths.PSObject.Properties)) { $j[$p.Name] = $(if ($null -eq $p.Value) { $null } else { Join-Path $Dir ([string]$p.Value) }) }
    }
    return [pscustomobject]$j
}

function ConvertTo-NvCarryTri($V) {
    if ($null -eq $V) { return $null }
    return [bool]$V
}

function ConvertTo-NvCarryRec($K) {
    if ($null -eq $K) { return $null }
    $ts = { param($v) if ($null -eq $v) { $null } else { [int64]$v } }
    switch ([string]$K.K) {
        'N' { return [ordered]@{ k = 'N'; own = [bool]$K.Own; on = [bool]$K.On } }
        'B' { return [ordered]@{ k = 'B'; ts = (& $ts $K.Ts) } }
        'H' { return [ordered]@{ k = 'H'; ts = (& $ts $K.Ts) } }
        'F' { return [ordered]@{ k = 'F' } }
        'A' { return [ordered]@{ k = 'A'; effort = [string]$K.Effort } }
        'S' { return [ordered]@{ k = 'S'; ultracode = (ConvertTo-NvCarryTri $K.S.Ultracode); level = [bool]$K.S.Level; effort = $(if ($null -eq $K.S.Effort) { $null } else { [string]$K.S.Effort }) } }
        default { throw "a record of kind '$($K.K)'" }
    }
}

function ConvertTo-NvCarrySay($S) {
    return [ordered]@{ ultracode = (ConvertTo-NvCarryTri $S.Ultracode); level = [bool]$S.Level; effort = $(if ($null -eq $S.Effort) { $null } else { [string]$S.Effort }) }
}

function Get-NvCarryBudget($In) {
    $b = @{}
    if ((Get-NvHas $In 'budget') -and $null -ne $In.budget) { $b['Budget'] = [int64]$In.budget }
    return $b
}

function Invoke-NvCarryTranscript($In, [string]$Case, [string]$Mode) {
    # settings, took and records: the transcript in a folder of the case's own
    $dir = Enter-NvData $Case
    $f = Join-Path $dir 'chat.jsonl'
    $text = Get-NvCarryText $In
    if (-not ((Get-NvHas $In 'noFile') -and $In.noFile)) { Write-NvCarryBytes $f $text }
    $bp = Get-NvCarryBudget $In
    if ($Mode -eq 'settings') {
        $a = Get-ChatSessionSettings -Path $f @bp
        $b = Get-ChatSessionSettings -Path $f -Chunk 777 @bp
        if ($a.Ultracode -ne $b.Ultracode -or $a.Effort -ne $b.Effort) { throw "read whole, '$($a.Ultracode)' '$($a.Effort)'; 777 bytes at a time, '$($b.Ultracode)' '$($b.Effort)'" }
        return [ordered]@{ ultracode = (ConvertTo-NvCarryTri $a.Ultracode); effort = $(if ($null -eq $a.Effort) { $null } else { [string]$a.Effort }) }
    }
    if ($Mode -eq 'took') {
        $from = 0
        if ((Get-NvHas $In 'fromLine') -and $null -ne $In.fromLine) {
            $ls = Get-NvCarryLines $In
            for ($i = 0; $i -lt [int]$In.fromLine; $i++) { $from += $ls[$i].Length + 1 }
        }
        if ((Get-NvHas $In 'from') -and $null -ne $In.from) { $from = [int64]$In.from }
        $path = $(if ((Get-NvHas $In 'noPath') -and $In.noPath) { '' } else { $f })
        $r = Get-ChatqRunTook -Path $path -From $from @bp
        return [ordered]@{ ultracode = (ConvertTo-NvCarryTri $r.Ultracode); effort = $(if ($null -eq $r.Effort) { $null } else { [string]$r.Effort }) }
    }
    $null = Get-ChatSessionRx
    $recs = @(foreach ($l in (Get-NvCarryLines $In)) { , (ConvertTo-NvCarryRec (Get-ChatSessionRecord $l)) })
    return [ordered]@{ recs = @($recs) }
}

function Invoke-NvCarryWorld($In, [string]$Case, [string]$Mode) {
    # rules and carry: files under the case's folder, the user's home stood in for
    $dir = Enter-NvData $Case
    $uh = Join-Path $dir 'home'
    function Get-ChatqHomeDir {
        param([string]$Provider, [string]$Override)
        if ($Override) { return $Override }
        if ($Provider -eq 'codex') { return (Join-Path $uh '.codex') }
        return (Join-Path $uh '.claude')
    }
    Write-NvCarryFiles $In $dir
    $job = Get-NvCarryJob $In $dir
    if ($Mode -eq 'rules') {
        $r = Get-ChatqRunRules $job
        return [ordered]@{ workflow = $(if ($null -eq $r.Workflow) { $null } else { [string]$r.Workflow })
            workflowIn = $(if ($null -eq $r.WorkflowIn) { $null } else { [string]$r.WorkflowIn })
            effortEnv = $(if ($null -eq $r.EffortEnv) { $null } else { [string]$r.EffortEnv }) }
    }
    $was = [Environment]::GetEnvironmentVariable($script:NvCarryEnvName)
    $set = $(if ((Get-NvHas $In 'effortEnv') -and $null -ne $In.effortEnv) { [string]$In.effortEnv } else { $null })
    [Environment]::SetEnvironmentVariable($script:NvCarryEnvName, $set)
    try { $c = Get-ChatqRunCarry $job }
    finally { [Environment]::SetEnvironmentVariable($script:NvCarryEnvName, $was) }
    $s = { param($v) if ($null -eq $v) { $null } else { [string]$v } }
    return [ordered]@{ ultracode = [bool]$c.Ultracode; effort = (& $s $c.Effort); held = (& $s $c.UltracodeHeld); heldBy = (& $s $c.HeldBy); ruleIn = (& $s $c.RuleIn) }
}

function Get-NvCarryAnswer($In, [string]$Case) {
    switch ([string]$In.kind) {
        'say' {
            if (Get-NvHas $In 'say') {
                $s = @((Get-NvCarryFixture).says)[[int]$In.say]
                return (ConvertTo-NvCarrySay (Read-ChatEffortSay -Text ([string]$s.text) -Version ([string]$s.version)))
            }
            $ver = $(if ($null -eq $In.version) { $null } else { [string]$In.version })
            return (ConvertTo-NvCarrySay (Read-ChatEffortSay -Text ([string]$In.text) -Version $ver))
        }
        'time' {
            $ms = ConvertFrom-ChatIsoTime ([string]$In.text)
            return [ordered]@{ ms = $(if ($null -eq $ms) { $null } else { [int64]$ms }) }
        }
        'jsontext' { return [ordered]@{ text = (Read-ChatJsonText ([string]$In.token)) } }
        'record' {
            $null = Get-ChatSessionRx
            return [ordered]@{ rec = (ConvertTo-NvCarryRec (Get-ChatSessionRecord ([string]$In.line))) }
        }
        'records' { return (Invoke-NvCarryTranscript $In $Case 'records') }
        'settings' { return (Invoke-NvCarryTranscript $In $Case 'settings') }
        'took' { return (Invoke-NvCarryTranscript $In $Case 'took') }
        'rules' { return (Invoke-NvCarryWorld $In $Case 'rules') }
        'carry' { return (Invoke-NvCarryWorld $In $Case 'carry') }
        'held' {
            $c = [pscustomobject]@{ Ultracode = $false; Effort = $null; UltracodeHeld = $In.carry.held; HeldBy = $In.carry.heldBy; RuleIn = $In.carry.ruleIn }
            return [ordered]@{ text = [string](Format-ChatqUltracodeHeld $c) }
        }
        'words' {
            $j = [pscustomobject](ConvertTo-NvCarryDict $In.job)
            return [ordered]@{ text = [string](Format-ChatqRunCarry $j) }
        }
        'confirm' {
            $j = [pscustomobject](ConvertTo-NvCarryDict $In.job)
            $took = $null
            if ($null -ne $In.took) { $took = @{ Ultracode = $In.took.ultracode; Effort = $In.took.effort } }
            $w = Confirm-ChatqRunCarry $j $took
            return [ordered]@{ text = [string]$w; job = $j }
        }
        default { throw "no run-carry kind '$($In.kind)'" }
    }
}

function ConvertTo-NvCarryDict($Obj) {
    $d = [ordered]@{}
    foreach ($p in @($Obj.PSObject.Properties)) { $d[$p.Name] = $p.Value }
    return $d
}

Register-NvVector -Name 'run-carry' -About 'What a queued Claude run carries of its chat''s session-only settings and what it took (src/queue.ps1: Get-ChatqRunCarry, Get-ChatqRunRules, Get-ChatqRunTook, Confirm-ChatqRunCarry, Format-ChatqUltracodeHeld, Format-ChatqRunCarry, Test-ChatqFreshChat) over the transcript reader of src/chatrm.ps1 (Get-ChatSessionSettings, Get-ChatSessionRecord, Read-ChatEffortSay, Read-ChatJsonText, ConvertFrom-ChatIsoTime). Kinds on input.kind: say, time, jsontext, record, records, settings, took, rules, carry, held, words, confirm. A transcript is input.lines or a case of tests/fixtures/session-vector.json (input.fixture), each @PAD@ filled with input.pad x''s, a newline after each line and input.tail after the last, written one byte a char; rules and carry read input.files under a folder the runner makes, with the job''s path, cwd and home as input.paths names in it, and the user''s home the folder''s home/.claude. input.effortEnv is CLAUDE_CODE_EFFORT_LEVEL in the watcher''s environment.' -Cases {
    $script:NvCarryT = [datetime]::new(2026, 10, 1, 10, 0, 0, [DateTimeKind]::Utc)
    $script:NvCarryN = 0
    $fx = Get-NvCarryFixture

    # --- say: Claude Code's /effort answers ---
    $i = 0
    foreach ($s in @($fx.says)) {
        $t = [string]$s.text
        New-NvCarryCase 'say' ("fixture {0}: {1} {2}" -f $i, $s.version, $t.Substring(0, [Math]::Min(40, $t.Length))) ([ordered]@{ say = $i })
        $i++
    }
    $sayCase = { param($Name, $Text, $Ver) New-NvCarryCase 'say' $Name ([ordered]@{ text = $Text; version = $Ver }) }
    & $sayCase 'on, a version of none' 'Ultracode on (this session only): dynamic workflows on every task. Effort stays xhigh.' $null
    & $sayCase 'on, a version that is no x.y.z' 'Ultracode on (this session only): dynamic workflows on every task. Effort stays xhigh.' 'dev'
    & $sayCase 'on, a text of white space around' ("  `t Ultracode on (this session only): dynamic. Effort stays max. " + [string][char]0xA0) '2.1.284'
    & $sayCase 'off, an ideographic space' ([string][char]0x3000 + 'Ultracode off. Effort stays max.') '2.1.284'
    & $sayCase 'on, a longer word' 'Ultracode onwards' '2.1.284'
    & $sayCase 'set, a level of the underscore' 'Set effort level to x_y (this session only): words' '2.1.284'
    & $sayCase 'set, capital letters' 'Set effort level to MAX (this session only): words' '2.1.284'
    & $sayCase 'set, no words after' 'Set effort level to high (this session only)' '2.1.284'
    & $sayCase 'set, saved' 'Set effort level to high (saved as your default): words' '2.1.284'
    & $sayCase 'nothing' '' '2.1.284'
    & $sayCase 'version 2.1.283, set to ultracode' 'Set effort level to ultracode (this session only): words' '2.1.283'
    & $sayCase 'version 2.1.9, a plain status' 'Effort level: high' '2.1.9'
    & $sayCase 'version 2.10.0, a plain status' 'Effort level: high' '2.10.0'
    & $sayCase 'version 3.0.0, a plain status' 'Effort level: high' '3.0.0'
    & $sayCase 'version 2.1.284.1' 'Effort level: high' '2.1.284.1'
    & $sayCase 'version 02.01.0284' 'Effort level: high' '02.01.0284'

    # --- time: JavaScript's Date.parse of a timestamp ---
    $timeCase = { param($Name, $Text) New-NvCarryCase 'time' $Name ([ordered]@{ text = $Text }) }
    & $timeCase 'a stamp as Claude Code writes it' '2026-09-20T10:00:03.000Z'
    & $timeCase 'no fraction' '2026-09-20T10:00:03Z'
    & $timeCase 'no seconds' '2026-09-20T10:00Z'
    & $timeCase 'a fraction of one digit' '2026-09-20T10:00:03.5Z'
    & $timeCase 'a fraction of two digits' '2026-09-20T10:00:03.57Z'
    & $timeCase 'a fraction of four digits' '2026-09-20T10:00:03.1239Z'
    & $timeCase 'a fraction of nine digits' '2026-09-20T10:00:03.123456789Z'
    & $timeCase 'a fraction and no seconds' '2026-09-20T10:00.5Z'
    & $timeCase 'an offset east' '2026-09-20T10:00:03.250+09:00'
    & $timeCase 'an offset west' '2026-09-20T10:00:03-05:30'
    & $timeCase 'an offset of 14 hours' '2026-09-20T10:00:03+14:00'
    & $timeCase 'an offset of 99:99' '2026-09-20T10:00:03+99:99'
    & $timeCase 'a lower-case z' '2026-09-20T10:00:03z'
    & $timeCase 'no zone' '2026-09-20T10:00:03'
    & $timeCase 'a space for the T' '2026-09-20 10:00:03Z'
    & $timeCase 'a date only' '2026-09-20'
    & $timeCase 'a space before' ' 2026-09-20T10:00:03Z'
    & $timeCase 'a newline after' "2026-09-20T10:00:03Z`n"
    & $timeCase 'month 13' '2026-13-20T10:00:03Z'
    & $timeCase 'month 0' '2026-00-20T10:00:03Z'
    & $timeCase 'day 31 of a short month' '2026-04-31T10:00:03Z'
    & $timeCase 'the 29th of February, not a leap year' '2026-02-29T10:00:03Z'
    & $timeCase 'the 29th of February, a leap year' '2024-02-29T10:00:03Z'
    & $timeCase 'the 29th of February, 2100' '2100-02-29T10:00:03Z'
    & $timeCase 'the 29th of February, 2000' '2000-02-29T10:00:03Z'
    & $timeCase 'hour 24' '2026-09-20T24:00:00Z'
    & $timeCase 'minute 60' '2026-09-20T10:60:00Z'
    & $timeCase 'second 60' '2026-09-20T10:00:60Z'
    & $timeCase 'the epoch' '1970-01-01T00:00:00.000Z'
    & $timeCase 'before the epoch' '1969-12-31T23:59:59.999Z'
    & $timeCase 'the first day of year 1' '0001-01-01T00:00:00Z'
    & $timeCase 'year 0' '0000-01-01T00:00:00Z'
    & $timeCase 'the first day of year 1, an offset east' '0001-01-01T00:00:00+01:00'
    & $timeCase 'the last day of year 9999' '9999-12-31T23:59:59.999Z'
    & $timeCase 'the last day of year 9999, an offset west' '9999-12-31T23:59:59.999-01:00'
    & $timeCase 'a year of five digits' '12026-09-20T10:00:03Z'
    & $timeCase 'a year of three digits' '202-09-20T10:00:03Z'
    & $timeCase 'digits of another script' ([string][char]0x0662 + '026-09-20T10:00:03Z')
    & $timeCase 'nothing' ''
    & $timeCase 'words' 'yesterday'

    # --- jsontext: a string token's text ---
    $tokCase = { param($Name, $Token) New-NvCarryCase 'jsontext' $Name ([ordered]@{ token = $Token }) }
    & $tokCase 'a word' '"sdk-cli"'
    & $tokCase 'nothing' '""'
    & $tokCase 'a quote and a slash' '"a\"b\\c\/d"'
    & $tokCase 'the escapes of a control' '"\b\f\n\r\t"'
    & $tokCase 'a unicode escape' '"caf\u00e9 \u00C9"'
    & $tokCase 'a pair of unicode escapes' '"\ud83d\ude00"'
    & $tokCase 'the bytes of UTF-8' ('"caf' + [string][char]0xC3 + [string][char]0xA9 + '"')
    & $tokCase 'bytes that are no UTF-8' ('"a' + [string][char]0xFF + 'b"')
    & $tokCase 'bytes of UTF-8 and an escape' ('"' + [string][char]0xC3 + [string][char]0xA9 + '\n"')
    & $tokCase 'a bare word' 'true'
    & $tokCase 'a number' '12'
    & $tokCase 'one quote' '"'
    & $tokCase 'a null' 'null'
    & $tokCase 'a list' '["a"]'

    # --- record: one transcript line as the walk counts it ---
    $recCase = { param($Name, $Line) New-NvCarryCase 'record' $Name ([ordered]@{ line = $Line }) }
    $eff = 'Set effort level to max (this session only): Maximum capability'
    $sayOn = 'Ultracode on (this session only): dynamic workflows on every task. Effort stays max.'
    & $recCase 'a prompt' (New-NvCarryHuman)
    & $recCase 'a prompt of a run' (New-NvCarryHuman 'a' 'sdk-cli')
    & $recCase 'a prompt of an SDK of TypeScript' (New-NvCarryHuman 'a' 'sdk-ts')
    & $recCase 'a prompt of an SDK of Python' (New-NvCarryHuman 'a' 'sdk-py')
    & $recCase 'a prompt of an entrypoint in capitals' (New-NvCarryHuman 'a' 'SDK-CLI')
    & $recCase 'a prompt of no entrypoint' (New-NvCarryHuman 'a' '')
    & $recCase 'a notice to enter' (New-NvCarryNotice 'enter')
    & $recCase 'a notice to exit' (New-NvCarryNotice 'exit')
    & $recCase 'a notice of a run' (New-NvCarryNotice 'enter' 'sdk-cli')
    & $recCase 'a notice of a run, no entrypoint' (New-NvCarryNotice 'exit' '')
    & $recCase 'an attachment of another type' ((New-NvCarryNotice 'enter').Replace('ultra_effort_enter', 'ultra_effort'))
    & $recCase 'a notice in a sidechain' ((New-NvCarryNotice 'enter').Replace('"isSidechain":false', '"isSidechain":true'))
    & $recCase 'a sidechain written as text' ((New-NvCarryNotice 'enter').Replace('"isSidechain":false', '"isSidechain":"true"'))
    & $recCase 'a compaction' (New-NvCarryCompact)
    & $recCase 'a compaction of a run' ((New-NvCarryCompact).Replace('"userType":"external"', '"userType":"external","entrypoint":"sdk-cli"'))
    & $recCase 'a compaction with no stamp' ((New-NvCarryCompact) -replace '"timestamp":"[^"]*",', '')
    & $recCase 'a compaction with a stamp that is no stamp' ((New-NvCarryCompact) -replace '"timestamp":"[^"]*"', '"timestamp":"soon"')
    & $recCase 'a compaction with a stamp that is a number' ((New-NvCarryCompact) -replace '"timestamp":"[^"]*"', '"timestamp":1790000000000')
    & $recCase 'a turn at a level' (New-NvCarryAsst 'high')
    & $recCase 'a turn of a run' (New-NvCarryAsst 'high' 'sdk-cli')
    & $recCase 'a turn at no level' (New-NvCarryAsst $null)
    & $recCase 'a turn at a level of nothing' ((New-NvCarryAsst 'high') -replace '"effort":"high"', '"effort":""')
    & $recCase 'a turn at a level that is a number' ((New-NvCarryAsst 'high') -replace '"effort":"high"', '"effort":5')
    & $recCase 'a turn at a level that is null' ((New-NvCarryAsst 'high') -replace '"effort":"high"', '"effort":null')
    & $recCase 'a turn of a sidechain' (New-NvCarryAsst 'high' 'claude-vscode' $true)
    & $recCase 'a turn at a level with an escape' ((New-NvCarryAsst 'high') -replace '"effort":"high"', '"effort":"hi\u0067h"')
    & $recCase 'a turn at a level of bytes of UTF-8' ((New-NvCarryAsst 'high') -replace '"effort":"high"', ('"effort":"h' + [string][char]0xC3 + [string][char]0xA9 + '"'))
    & $recCase 'a turn, its key with an escape' ((New-NvCarryAsst 'high') -replace '"effort":"high"', '"eff\u006frt":"high"')
    & $recCase 'a turn, its type with an escape' ((New-NvCarryAsst 'high') -replace '"type":"assistant"', '"type":"assis\u0074ant"')
    & $recCase 'a turn, its type in other letters' ((New-NvCarryAsst 'high') -replace '"type":"assistant"', '"type":"Assistant"')
    & $recCase 'a turn, a key in other letters' ((New-NvCarryAsst 'high') -replace '"type":"assistant"', '"Type":"assistant"')
    & $recCase 'a turn, the level twice' ((New-NvCarryAsst 'high') -replace '"effort":"high"', '"effort":"low","effort":"max"')
    & $recCase 'a say of the level' (New-NvCarrySay $eff 'effort')
    & $recCase 'a say of the level, no command named' (New-NvCarrySay $eff)
    & $recCase 'a say of another command' (New-NvCarrySay $eff 'model')
    & $recCase 'a say of the command in capitals' (New-NvCarrySay $eff 'EFFORT')
    & $recCase 'a say of Ultracode' (New-NvCarrySay $sayOn 'effort')
    & $recCase 'a say that says nothing' (New-NvCarrySay 'Effort level: high' 'effort')
    & $recCase 'a say of a run' ((New-NvCarrySay $eff 'effort').Replace('"userType":"external"', '"userType":"external","entrypoint":"sdk-cli"'))
    & $recCase 'a say, its command run null' ((New-NvCarrySay $eff 'effort') -replace '"commandRun":\{[^}]*\}', '"commandRun":null')
    & $recCase 'a say, its command run 0' ((New-NvCarrySay $eff 'effort') -replace '"commandRun":\{[^}]*\}', '"commandRun":0')
    & $recCase 'a say, its command run 0.0e5' ((New-NvCarrySay $eff 'effort') -replace '"commandRun":\{[^}]*\}', '"commandRun":0.0e5')
    & $recCase 'a say, its command run "" ' ((New-NvCarrySay $eff 'effort') -replace '"commandRun":\{[^}]*\}', '"commandRun":""')
    & $recCase 'a say, its command run false' ((New-NvCarrySay $eff 'effort') -replace '"commandRun":\{[^}]*\}', '"commandRun":false')
    & $recCase 'a say, its command run a word' ((New-NvCarrySay $eff 'effort') -replace '"commandRun":\{[^}]*\}', '"commandRun":"effort"')
    & $recCase 'a say, its content a list' ((New-NvCarrySay $eff 'effort') -replace '"content":"[^"]*"', '"content":["x"]')
    & $recCase 'a say, its content two stdouts' ((New-NvCarrySay $eff 'effort') -replace '</local-command-stdout>', '</local-command-stdout><local-command-stdout>Ultracode off.</local-command-stdout>')
    & $recCase 'a say, no stdout' ((New-NvCarrySay $eff 'effort') -replace 'local-command-stdout', 'local-command-stderr')
    & $recCase 'a say, a version of its own' ((New-NvCarrySay 'Set effort level to ultracode (this session only): words' 'effort') -replace '"version":"2.1.284"', '"version":"2.1.283"')
    & $recCase 'a say, its stdout across lines' ((New-NvCarrySay $eff 'effort') -replace '<local-command-stdout>', '<local-command-stdout>\n')
    & $recCase 'a tool result' (New-NvCarryResult 'text')
    & $recCase 'a tool result, the words in a text' (New-NvCarryResult '"type":"tool_result"')
    & $recCase 'a user record whose message is a string' (New-NvCarryLine ([ordered]@{ type = 'user'; message = 'tool_result'; uuid = (New-NvCarryId); timestamp = (Get-NvCarryAt) }))
    & $recCase 'a user record of a list with no tool result' (New-NvCarryLine ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'text'; text = 'tool_result' }) }; uuid = (New-NvCarryId); timestamp = (Get-NvCarryAt)
                origin = [ordered]@{ kind = 'human' } }))
    & $recCase 'a user record of a list with a tool result among text' (New-NvCarryLine ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'text'; text = 'a' }, [ordered]@{ type = 'tool_result'; content = 'b' }) }; uuid = (New-NvCarryId); timestamp = (Get-NvCarryAt)
                origin = [ordered]@{ kind = 'human' } }))
    & $recCase 'a user record of a list of lists' (New-NvCarryLine ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = @(, @([ordered]@{ type = 'tool_result' })) }; uuid = (New-NvCarryId); timestamp = (Get-NvCarryAt) }))
    & $recCase 'a prompt of another origin' ((New-NvCarryHuman) -replace '"origin":\{"kind":"human"\}', '"origin":{"kind":"task-notification"}')
    & $recCase 'a prompt of an origin with a key twice' ((New-NvCarryHuman) -replace '"origin":\{"kind":"human"\}', '"origin":{"kind":"task","kind":"human"}')
    & $recCase 'a prompt of an origin in capitals' ((New-NvCarryHuman) -replace '"origin":\{"kind":"human"\}', '"origin":{"kind":"Human"}')
    & $recCase 'a prompt of an origin that is null' ((New-NvCarryHuman) -replace '"origin":\{"kind":"human"\}', '"origin":null')
    & $recCase 'a prompt of no origin' ((New-NvCarryHuman) -replace '"origin":\{"kind":"human"\},', '')
    & $recCase 'a prompt of a meta' ((New-NvCarryHuman) -replace '"permissionMode"', '"isMeta":true,"permissionMode"')
    & $recCase 'a prompt of a meta that is 1' ((New-NvCarryHuman) -replace '"permissionMode"', '"isMeta":1,"permissionMode"')
    & $recCase 'a prompt of a meta that is 0' ((New-NvCarryHuman) -replace '"permissionMode"', '"isMeta":0,"permissionMode"')
    & $recCase 'a prompt of a meta that is -0.0' ((New-NvCarryHuman) -replace '"permissionMode"', '"isMeta":-0.0,"permissionMode"')
    & $recCase 'a prompt of a meta that is 0e5' ((New-NvCarryHuman) -replace '"permissionMode"', '"isMeta":0e5,"permissionMode"')
    & $recCase 'a prompt of a meta that is 00.5' ((New-NvCarryHuman) -replace '"permissionMode"', '"isMeta":0.5,"permissionMode"')
    & $recCase 'a prompt of a meta that is "false"' ((New-NvCarryHuman) -replace '"permissionMode"', '"isMeta":"false","permissionMode"')
    & $recCase 'a prompt of a meta that is null' ((New-NvCarryHuman) -replace '"permissionMode"', '"isMeta":null,"permissionMode"')
    & $recCase 'a prompt that is a compact summary' ((New-NvCarryHuman) -replace '"permissionMode"', '"isCompactSummary":true,"permissionMode"')
    & $recCase 'a prompt that is a compact summary of false' ((New-NvCarryHuman) -replace '"permissionMode"', '"isCompactSummary":false,"permissionMode"')
    & $recCase 'a prompt with no stamp' ((New-NvCarryHuman) -replace '"timestamp":"[^"]*",', '')
    & $recCase 'a prompt, a stamp at a time zone' ((New-NvCarryHuman) -replace '"timestamp":"([^"]*)Z"', '"timestamp":"$1+09:00"')
    & $recCase 'a meta user record' ((New-NvCarryHuman) -replace '"origin":\{"kind":"human"\},', '"isMeta":true,')
    & $recCase 'another user record' ((New-NvCarryHuman) -replace '"origin":\{"kind":"human"\},', '')
    & $recCase 'a system record' (New-NvCarryLine ([ordered]@{ type = 'system'; subtype = 'info'; content = 'x' }))
    & $recCase 'a summary record' '{"type":"summary","summary":"x","leafUuid":"u"}'
    & $recCase 'a record with a type of nothing' '{"type":"","subtype":"compact_boundary"}'
    & $recCase 'a compaction of its words only' '{"type":"system","subtype":"compact_boundary"}'
    & $recCase 'an empty object' '{}'
    & $recCase 'an empty line' ''
    & $recCase 'a list' '[]'
    & $recCase 'a number' '12'
    & $recCase 'white space around an object' ("  `t" + (New-NvCarryAsst 'high') + " `r")
    & $recCase 'a carriage return after an object' ((New-NvCarryAsst 'high') + "`r")
    & $recCase 'a newline after an object' ((New-NvCarryAsst 'high') + "`n")
    & $recCase 'a mark of byte order before an object' ([string][char]0xEF + [string][char]0xBB + [string][char]0xBF + (New-NvCarryAsst 'high'))
    & $recCase 'a space after a colon' '{"type": "assistant","effort":"high"}'
    & $recCase 'a space after a comma' '{"type":"assistant", "effort":"high"}'
    & $recCase 'a space inside the braces' '{ "type":"assistant","effort":"high" }'
    & $recCase 'a trailing comma' '{"type":"assistant","effort":"high",}'
    & $recCase 'a missing comma' '{"type":"assistant""effort":"high"}'
    & $recCase 'a single quote' "{'type':'assistant','effort':'high'}"
    & $recCase 'text after an object' ((New-NvCarryAsst 'high') + 'x')
    & $recCase 'an object after an object' ((New-NvCarryAsst 'high') + '{}')
    & $recCase 'an unclosed object' '{"type":"assistant","effort":"high"'
    & $recCase 'a cut string' '{"type":"assistant","effort":"hi'
    & $recCase 'a bad escape' '{"type":"assistant","effort":"h\qigh"}'
    & $recCase 'a short unicode escape' '{"type":"assistant","effort":"h\u00g1"}'
    & $recCase 'a control in a string' ('{"type":"assistant","effort":"hi' + [string][char]9 + 'gh"}')
    & $recCase 'a DEL in a string' ('{"type":"assistant","effort":"hi' + [string][char]0x7F + 'gh"}')
    & $recCase 'a bare word as a value' '{"type":"assistant","effort":high}'
    & $recCase 'a number with a leading zero' '{"type":"assistant","effort":"high","n":01}'
    & $recCase 'a number with a plus' '{"type":"assistant","effort":"high","n":+1}'
    & $recCase 'a number with a bare point' '{"type":"assistant","effort":"high","n":1.}'
    & $recCase 'a number with a leading point' '{"type":"assistant","effort":"high","n":.5}'
    & $recCase 'a number with an exponent' '{"type":"assistant","effort":"high","n":-1.5e+10}'
    & $recCase 'a number with a bare exponent' '{"type":"assistant","effort":"high","n":1e}'
    & $recCase 'a number that is a minus' '{"type":"assistant","effort":"high","n":-}'
    & $recCase 'a number then a letter' '{"type":"assistant","effort":"high","n":1a}'
    & $recCase 'literals' '{"type":"assistant","effort":"high","a":true,"b":false,"c":null}'
    & $recCase 'a literal in capitals' '{"type":"assistant","effort":"high","a":True}'
    & $recCase 'a literal then a letter' '{"type":"assistant","effort":"high","a":truex}'
    & $recCase 'a value that is a nested object' '{"type":"assistant","effort":"high","a":{"b":{"c":[1,2,{"d":"}"}]}}}'
    & $recCase 'a value that is a nested list with a spaced object' '{"type":"assistant","effort":"high","a":[1, 2]}'
    & $recCase 'a nested value, unbalanced' '{"type":"assistant","effort":"high","a":{"b":[}]}}'
    & $recCase 'a nested value, a brace of another kind closing' '{"type":"assistant","effort":"high","a":[1,2}}'
    & $recCase 'a nested value, a bracket as a brace' '{"type":"assistant","effort":"high","a":{"b":1]}'
    & $recCase 'a nested value, a string with a brace' '{"type":"assistant","effort":"high","a":["}{"]}'
    & $recCase 'a nested value, a bad string' '{"type":"assistant","effort":"high","a":["\q"]}'
    & $recCase 'a nested value, white space' '{"type":"assistant","effort":"high","a":{"b": 1}}'
    & $recCase 'a nested value, a bare word' '{"type":"assistant","effort":"high","a":[x]}'
    & $recCase 'a key that is no string' '{type:"assistant"}'
    & $recCase 'a key twice' '{"type":"user","type":"assistant","effort":"high"}'
    & $recCase 'two colons' '{"type"::"assistant"}'
    & $recCase 'no value' '{"type":}'
    & $recCase 'a comma first' '{,"type":"assistant"}'

    # --- settings and records over the contract's transcripts ---
    foreach ($c in @($fx.cases)) {
        New-NvCarryCase 'settings' ([string]$c.name) ([ordered]@{ fixture = [string]$c.name; budget = $(if ($c.PSObject.Properties['budget']) { $c.budget } else { $null }) })
    }
    foreach ($c in @($fx.cases)) {
        New-NvCarryCase 'records' ([string]$c.name) ([ordered]@{ fixture = [string]$c.name })
    }
    $setCase = { param($Name, $Lines, $Over = $null) $o = [ordered]@{ lines = @($Lines) }; if ($Over) { foreach ($k in $Over.Keys) { $o[$k] = $Over[$k] } }; New-NvCarryCase 'settings' $Name $o }
    & $setCase 'the file is not there' @() ([ordered]@{ noFile = $true })
    & $setCase 'an empty file' @()
    & $setCase 'a half-written last line, a prompt' @((New-NvCarryNotice 'enter'), (New-NvCarryAsst 'high')) ([ordered]@{ tail = ((New-NvCarryHuman) -replace '"gitBranch":"main"\}$', '') })
    & $setCase 'a half-written last line, a whole notice' @((New-NvCarryHuman)) ([ordered]@{ tail = (New-NvCarryNotice 'enter') })
    & $setCase 'a notice with a carriage return' @((New-NvCarryHuman), ((New-NvCarryNotice 'enter') + "`r"), (New-NvCarryHuman))
    & $setCase 'a blank line between' @((New-NvCarryHuman), '', (New-NvCarryNotice 'enter'), '', (New-NvCarryHuman))
    & $setCase 'a notice of a run before a prompt of the chat' @((New-NvCarryNotice 'enter'), (New-NvCarryHuman), (New-NvCarryNotice 'exit' 'sdk-cli'), (New-NvCarryHuman))
    & $setCase 'a say, a run after' (@((New-NvCarryHuman), (New-NvCarrySay 'Set effort level to max (this session only): words' 'effort'), (New-NvCarryAsst 'max')) + (Get-NvCarryRun 'exit' 'low'))
    & $setCase 'a long record of a notice, after the prompt' @((New-NvCarryHuman), ((New-NvCarryNotice 'enter') -replace '"parentUuid":"[^"]*"', '"parentUuid":"@PAD@"'), (New-NvCarryAsst 'max')) ([ordered]@{ pad = 1100000 })
    & $setCase 'a long record of a notice, before the prompt' @(((New-NvCarryNotice 'enter') -replace '"parentUuid":"[^"]*"', '"parentUuid":"@PAD@"'), (New-NvCarryHuman), (New-NvCarryAsst 'max')) ([ordered]@{ pad = 2100000 })
    & $setCase 'a prompt of bytes of UTF-8' @((New-NvCarryNotice 'enter'), ((New-NvCarryHuman) -replace '"content":"a"', ('"content":"caf' + [string][char]0xC3 + [string][char]0xA9 + '"')), (New-NvCarryAsst 'xhigh'))

    # --- took: what a run took ---
    $tookCase = { param($Name, $Lines, $Over = $null) $o = [ordered]@{ lines = @($Lines) }; if ($Over) { foreach ($k in $Over.Keys) { $o[$k] = $Over[$k] } }; New-NvCarryCase 'took' $Name $o }
    $before = @((New-NvCarryHuman), (New-NvCarryNotice 'enter'), (New-NvCarryAsst 'xhigh'))
    $run = @(Get-NvCarryRun $null 'max')
    & $tookCase 'a run that began with Ultracode on, no notice of its own' ($before + $run) ([ordered]@{ fromLine = 3 })
    & $tookCase 'a run that began with Ultracode on, a notice of its own that exits' ($before + (Get-NvCarryRun 'exit' 'max')) ([ordered]@{ fromLine = 3 })
    & $tookCase 'a run that began with Ultracode off, a notice of its own that enters' (@((New-NvCarryHuman), (New-NvCarryNotice 'exit'), (New-NvCarryAsst 'xhigh')) + (Get-NvCarryRun 'enter' 'max')) ([ordered]@{ fromLine = 3 })
    & $tookCase 'a run with a notice of the chat after its start' ($before + @((New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryNotice 'exit'), (New-NvCarryAsst 'max' 'sdk-cli'))) ([ordered]@{ fromLine = 3 })
    & $tookCase 'a run, two notices of its own, the last' ($before + @((New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryNotice 'enter' 'sdk-cli'), (New-NvCarryNotice 'exit' 'sdk-cli'), (New-NvCarryAsst 'max' 'sdk-cli'))) ([ordered]@{ fromLine = 3 })
    & $tookCase 'a run with no notice and none before' (@((New-NvCarryHuman), (New-NvCarryAsst 'xhigh')) + $run) ([ordered]@{ fromLine = 2 })
    & $tookCase 'a run with a compaction since the notice' (@((New-NvCarryNotice 'enter'), (New-NvCarryHuman), (New-NvCarryCompact), (New-NvCarryHuman), (New-NvCarryAsst 'xhigh')) + $run) ([ordered]@{ fromLine = 5 })
    & $tookCase 'a run with a notice since the compaction' (@((New-NvCarryCompact), (New-NvCarryNotice 'enter'), (New-NvCarryHuman), (New-NvCarryAsst 'xhigh')) + $run) ([ordered]@{ fromLine = 4 })
    & $tookCase 'a run with a notice, a compaction, a notice' (@((New-NvCarryNotice 'exit'), (New-NvCarryCompact), (New-NvCarryNotice 'enter'), (New-NvCarryAsst 'xhigh')) + $run) ([ordered]@{ fromLine = 4 })
    & $tookCase 'a run with a notice that a prompt quotes, before it' (@((New-NvCarryHuman 'the ultra_effort_enter notice'), ((New-NvCarryHuman '"ultra_effort_enter" and "compact_boundary"')), (New-NvCarryAsst 'xhigh')) + $run) ([ordered]@{ fromLine = 3 })
    & $tookCase 'a run whose turn quotes a notice' (@((New-NvCarryNotice 'enter')) + @((New-NvCarryHuman 'x' 'sdk-cli'), ((New-NvCarryAsst 'max' 'sdk-cli') -replace '"text":"done"', '"text":"\"ultra_effort_exit\""'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with a turn at no level, then one at a level' (@((New-NvCarryNotice 'enter')) + @((New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryAsst $null 'sdk-cli'), (New-NvCarryAsst 'high' 'sdk-cli'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with a turn of the chat first' (@((New-NvCarryNotice 'enter')) + @((New-NvCarryAsst 'low'), (New-NvCarryAsst 'high' 'sdk-cli'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with a sidechain turn first' (@((New-NvCarryNotice 'enter')) + @((New-NvCarryAsst 'low' 'sdk-cli' $true), (New-NvCarryAsst 'high' 'sdk-cli'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with a sidechain that is a word' (@((New-NvCarryNotice 'enter')) + @(((New-NvCarryAsst 'low' 'sdk-cli') -replace '"isSidechain":false', '"isSidechain":"true"'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with a turn at a level of nothing' (@((New-NvCarryNotice 'enter')) + @(((New-NvCarryAsst 'low' 'sdk-cli') -replace '"effort":"low"', '"effort":""'), (New-NvCarryAsst 'high' 'sdk-cli'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with a turn at a level that is a number' (@((New-NvCarryNotice 'enter')) + @(((New-NvCarryAsst 'low' 'sdk-cli') -replace '"effort":"low"', '"effort":3'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with an SDK of TypeScript' (@((New-NvCarryNotice 'enter')) + @((New-NvCarryAsst 'low' 'sdk-ts'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with an SDK of Python' (@((New-NvCarryNotice 'enter')) + @((New-NvCarryAsst 'low' 'sdk-py'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with an SDK in capitals' (@((New-NvCarryNotice 'enter')) + @((New-NvCarryAsst 'low' 'SDK-CLI'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with an entrypoint key in capitals' (@((New-NvCarryNotice 'enter')) + @(((New-NvCarryAsst 'low' 'sdk-cli') -replace '"entrypoint"', '"ENTRYPOINT"'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with the type key in capitals' (@((New-NvCarryNotice 'enter')) + @(((New-NvCarryAsst 'low' 'sdk-cli') -replace '"type":"assistant"', '"TYPE":"assistant","type":"assistant"'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with the level twice' (@((New-NvCarryNotice 'enter')) + @(((New-NvCarryAsst 'low' 'sdk-cli') -replace '"effort":"low"', '"effort":"high","effort":"max"'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with the level in capitals of its key' (@((New-NvCarryNotice 'enter')) + @(((New-NvCarryAsst 'low' 'sdk-cli') -replace '"effort":"low"', '"effort":"low","Effort":"max"'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with a level with an escape' (@((New-NvCarryNotice 'enter')) + @(((New-NvCarryAsst 'low' 'sdk-cli') -replace '"effort":"low"', '"effort":"m\u0061x"'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with a turn that is no whole record' (@((New-NvCarryNotice 'enter')) + @(((New-NvCarryAsst 'low' 'sdk-cli') -replace '"gitBranch":"main"\}$', '"gitBranch":"main"'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with a turn that has a space' (@((New-NvCarryNotice 'enter')) + @(((New-NvCarryAsst 'low' 'sdk-cli') -replace '"effort":"low"', '"effort": "low"'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with blank lines' (@((New-NvCarryNotice 'enter')) + @('', (New-NvCarryHuman 'x' 'sdk-cli'), '', (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with no turn' (@((New-NvCarryNotice 'enter')) + @((New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryNotice 'exit' 'sdk-cli'))) ([ordered]@{ fromLine = 1 })
    & $tookCase 'a run with a turn after a half-written line' (@((New-NvCarryNotice 'enter')) + @((New-NvCarryHuman 'x' 'sdk-cli'))) ([ordered]@{ fromLine = 1; tail = ((New-NvCarryAsst 'low' 'sdk-cli')) })
    & $tookCase 'a run with a notice of a run, the file ending on it' (@((New-NvCarryNotice 'enter')) + @((New-NvCarryHuman 'x' 'sdk-cli'))) ([ordered]@{ fromLine = 1; tail = (New-NvCarryNotice 'exit' 'sdk-cli') })
    & $tookCase 'a start at the end of the file' ($before) ([ordered]@{ fromLine = 3 })
    & $tookCase 'a start past the end of the file' ($before + $run) ([ordered]@{ from = 99999999 })
    & $tookCase 'a start before the file' ($before + $run) ([ordered]@{ from = -1 })
    & $tookCase 'a start in the middle of a line' ($before + $run) ([ordered]@{ fromLine = 3; from = 1000 })
    & $tookCase 'a start in the middle of a notice, the rest of it' (@((New-NvCarryNotice 'enter' 'sdk-cli'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ from = 40 })
    & $tookCase 'a budget of nothing' ($before + $run) ([ordered]@{ fromLine = 3; budget = 0 })
    & $tookCase 'a budget below nothing' ($before + $run) ([ordered]@{ fromLine = 3; budget = -5 })
    & $tookCase 'a budget of 100 bytes' ($before + $run) ([ordered]@{ fromLine = 3; budget = 100 })
    & $tookCase 'a budget of 1000 bytes, the turn within' ($before + $run) ([ordered]@{ fromLine = 3; budget = 1000 })
    & $tookCase 'no path' ($before + $run) ([ordered]@{ fromLine = 3; noPath = $true })
    & $tookCase 'a path of no file' ($before + $run) ([ordered]@{ fromLine = 3; noFile = $true })
    & $tookCase 'a file of nothing' @() ([ordered]@{ from = 0 })
    & $tookCase 'a long result before the turn, past a read of 1 MB' (@((New-NvCarryNotice 'enter'), (New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryResult), (New-NvCarryNotice 'exit' 'sdk-cli'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 1; pad = 1200000 })
    & $tookCase 'a long result before the turn, a read of 1 MB cut in it' (@((New-NvCarryNotice 'enter'), (New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryResult), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 1; pad = 1048000 })
    & $tookCase 'a long result before the turn, past the budget' (@((New-NvCarryNotice 'enter'), (New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryResult), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 1; pad = 1200000; budget = 1048576 })
    & $tookCase 'a long result before the turn, a turn after two reads' (@((New-NvCarryNotice 'enter'), (New-NvCarryResult), (New-NvCarryResult), (New-NvCarryResult), (New-NvCarryNotice 'exit' 'sdk-cli'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 1; pad = 900000 })
    & $tookCase 'a long result before the start, the notice before it' (@((New-NvCarryNotice 'enter'), (New-NvCarryResult), (New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 2; pad = 1200000 })
    & $tookCase 'a long result before the start, the notice past the budget' (@((New-NvCarryNotice 'enter'), (New-NvCarryResult), (New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 2; pad = 1200000; budget = 1048576 })
    & $tookCase 'a long result before the start, no notice anywhere' (@((New-NvCarryHuman), (New-NvCarryResult), (New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 2; pad = 1200000 })
    & $tookCase 'a long result before the start, a compaction past a read' (@((New-NvCarryNotice 'enter'), (New-NvCarryCompact), (New-NvCarryResult), (New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 3; pad = 1200000 })
    & $tookCase 'a long notice before the start' (@(((New-NvCarryNotice 'enter') -replace '"parentUuid":"[^"]*"', '"parentUuid":"@PAD@"'), (New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 1; pad = 1100000 })
    & $tookCase 'a long notice before the start, past the budget' (@(((New-NvCarryNotice 'enter') -replace '"parentUuid":"[^"]*"', '"parentUuid":"@PAD@"'), (New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 1; pad = 1100000; budget = 1048576 })
    & $tookCase 'a long notice that is the start' (@(((New-NvCarryNotice 'exit' 'sdk-cli') -replace '"parentUuid":"[^"]*"', '"parentUuid":"@PAD@"'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 0; pad = 1100000 })
    & $tookCase 'three long results then the notice' (@((New-NvCarryNotice 'enter'), (New-NvCarryResult), (New-NvCarryResult), (New-NvCarryResult), (New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 4; pad = 1000000 })
    & $tookCase 'a notice between two reads back' (@((New-NvCarryResult), (New-NvCarryNotice 'enter'), (New-NvCarryResult), (New-NvCarryHuman 'x' 'sdk-cli'), (New-NvCarryAsst 'low' 'sdk-cli'))) ([ordered]@{ fromLine = 3; pad = 700000 })

    # --- rules: the settings a run loads ---
    $rulesCase = { param($Name, $Files, $Over = $null) $o = [ordered]@{ job = (New-NvCarryJob); paths = [ordered]@{ cwd = 'proj' }; files = @($Files) }; if ($Over) { foreach ($k in $Over.Keys) { $o[$k] = $Over[$k] } }; New-NvCarryCase 'rules' $Name $o }
    $user = 'home/.claude/settings.json'
    $proj = 'proj/.claude/settings.json'
    $loc = 'proj/.claude/settings.local.json'
    $perm = { param($Kind, $Rules) [ordered]@{ permissions = [ordered]@{ $Kind = @($Rules) } } }
    & $rulesCase 'no files' @()
    & $rulesCase 'a user deny' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow')))
    & $rulesCase 'a project ask' @((New-NvCarrySettings $proj (& $perm 'ask' 'Workflow')))
    & $rulesCase 'a local allow' @((New-NvCarrySettings $loc (& $perm 'allow' 'Workflow')))
    & $rulesCase 'an allow of the whole tool with a star' @((New-NvCarrySettings $user (& $perm 'allow' 'Workflow(*)')))
    & $rulesCase 'an allow of a named workflow' @((New-NvCarrySettings $user (& $perm 'allow' 'Workflow(away-run)')))
    & $rulesCase 'a deny of a named workflow' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow(away-run)')))
    & $rulesCase 'an ask of a named workflow' @((New-NvCarrySettings $user (& $perm 'ask' 'Workflow(away-run)')))
    & $rulesCase 'a deny of Workflow()' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow()')))
    & $rulesCase 'a deny of Workflow(' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow(')))
    & $rulesCase 'a deny of Workflow)' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow)')))
    & $rulesCase 'a deny of another tool' @((New-NvCarrySettings $user (& $perm 'deny' 'WorkflowX')))
    & $rulesCase 'a deny of a tool that ends so' @((New-NvCarrySettings $user (& $perm 'deny' 'MyWorkflow')))
    & $rulesCase 'a deny in capitals' @((New-NvCarrySettings $user (& $perm 'deny' 'workflow')))
    & $rulesCase 'a deny with white space around' @((New-NvCarrySettings $user (& $perm 'deny' "  Workflow `t")))
    & $rulesCase 'a deny of Workflow with a space before its bracket' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow (x)')))
    & $rulesCase 'an allow of Workflow(*) with white space' @((New-NvCarrySettings $user (& $perm 'allow' ' Workflow(*) ')))
    & $rulesCase 'a deny that is a string, not a list' @((New-NvCarrySettings $user '{"permissions":{"deny":"Workflow"}}'))
    & $rulesCase 'a deny that is a list of one list' @((New-NvCarrySettings $user '{"permissions":{"deny":[["Workflow"]]}}'))
    & $rulesCase 'a deny of items that are no strings' @((New-NvCarrySettings $user '{"permissions":{"deny":[1,null,true,{"a":"Workflow"},"Workflow"]}}'))
    & $rulesCase 'a deny that is an object' @((New-NvCarrySettings $user '{"permissions":{"deny":{"a":"Workflow"}}}'))
    & $rulesCase 'a deny that is a number' @((New-NvCarrySettings $user '{"permissions":{"deny":5}}'))
    & $rulesCase 'permissions that are a list' @((New-NvCarrySettings $user '{"permissions":[{"deny":["Workflow"]}]}'))
    & $rulesCase 'permissions that are a list of one' @((New-NvCarrySettings $user '{"permissions":[{"deny":["Workflow"]}]}'))
    & $rulesCase 'permissions that are a string' @((New-NvCarrySettings $user '{"permissions":"deny"}'))
    & $rulesCase 'the names in capitals' @((New-NvCarrySettings $user '{"PERMISSIONS":{"Deny":["Workflow"]}}'))
    & $rulesCase 'allow, ask and deny in one file' @((New-NvCarrySettings $user '{"permissions":{"allow":["Workflow"],"ask":["Workflow"],"deny":["Workflow"]}}'))
    & $rulesCase 'allow and ask in one file' @((New-NvCarrySettings $user '{"permissions":{"allow":["Workflow"],"ask":["Workflow"]}}'))
    & $rulesCase 'user allow, project ask, local deny' @((New-NvCarrySettings $user (& $perm 'allow' 'Workflow')), (New-NvCarrySettings $proj (& $perm 'ask' 'Workflow')), (New-NvCarrySettings $loc (& $perm 'deny' 'Workflow')))
    & $rulesCase 'user deny, project ask, local allow' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow')), (New-NvCarrySettings $proj (& $perm 'ask' 'Workflow')), (New-NvCarrySettings $loc (& $perm 'allow' 'Workflow')))
    & $rulesCase 'user ask, project ask' @((New-NvCarrySettings $user (& $perm 'ask' 'Workflow')), (New-NvCarrySettings $proj (& $perm 'ask' 'Workflow')))
    & $rulesCase 'user allow, project allow' @((New-NvCarrySettings $user (& $perm 'allow' 'Workflow')), (New-NvCarrySettings $proj (& $perm 'allow' 'Workflow')))
    & $rulesCase 'user allow, local ask' @((New-NvCarrySettings $user (& $perm 'allow' 'Workflow')), (New-NvCarrySettings $loc (& $perm 'ask' 'Workflow')))
    & $rulesCase 'project deny, local deny' @((New-NvCarrySettings $proj (& $perm 'deny' 'Workflow')), (New-NvCarrySettings $loc (& $perm 'deny' 'Workflow')))
    & $rulesCase 'the effort in the user env' @((New-NvCarrySettings $user '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":"high"}}'))
    & $rulesCase 'the effort in the project env, the user without' @((New-NvCarrySettings $user '{"env":{}}'), (New-NvCarrySettings $proj '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":"high"}}'))
    & $rulesCase 'the effort in the local env and the project env' @((New-NvCarrySettings $proj '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":"low"}}'), (New-NvCarrySettings $loc '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":"high"}}'))
    & $rulesCase 'the effort of nothing' @((New-NvCarrySettings $user '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":""}}'))
    & $rulesCase 'the effort that is null' @((New-NvCarrySettings $user '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":null}}'))
    & $rulesCase 'the effort that is a number' @((New-NvCarrySettings $user '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":5}}'))
    & $rulesCase 'the effort that is 0' @((New-NvCarrySettings $user '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":0}}'))
    & $rulesCase 'the effort that is false' @((New-NvCarrySettings $user '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":false}}'))
    & $rulesCase 'the effort that is a list of nothing' @((New-NvCarrySettings $user '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":[]}}'))
    & $rulesCase 'the effort that is a list of one' @((New-NvCarrySettings $user '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":["high"]}}'))
    & $rulesCase 'the effort that is an object' @((New-NvCarrySettings $user '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":{"a":1}}}'))
    & $rulesCase 'the effort in a name of capitals' @((New-NvCarrySettings $user '{"env":{"claude_code_effort_level":"high"}}'))
    & $rulesCase 'an env that is a list' @((New-NvCarrySettings $user '{"env":[{"CLAUDE_CODE_EFFORT_LEVEL":"high"}]}'))
    & $rulesCase 'an env that is a string' @((New-NvCarrySettings $user '{"env":"CLAUDE_CODE_EFFORT_LEVEL"}'))
    & $rulesCase 'the effort and a rule in different files' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow')), (New-NvCarrySettings $proj '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":"high"}}'))
    & $rulesCase 'the effort and a rule in one file whose permissions are no object' @((New-NvCarrySettings $user '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":"high"},"permissions":5}'))
    & $rulesCase 'a user file that is spoilt' @((New-NvCarrySettings $user '{"permissions":'), (New-NvCarrySettings $proj (& $perm 'deny' 'Workflow')))
    & $rulesCase 'a user file of nothing' @((New-NvCarrySettings $user ''), (New-NvCarrySettings $proj (& $perm 'deny' 'Workflow')))
    & $rulesCase 'a user file of white space' @((New-NvCarrySettings $user "  `n"), (New-NvCarrySettings $proj (& $perm 'deny' 'Workflow')))
    & $rulesCase 'a user file of null' @((New-NvCarrySettings $user 'null'), (New-NvCarrySettings $proj (& $perm 'deny' 'Workflow')))
    & $rulesCase 'a user file that is a list' @((New-NvCarrySettings $user '[{"permissions":{"deny":["Workflow"]}}]'))
    & $rulesCase 'a user file that is a list of two' @((New-NvCarrySettings $user '[{"permissions":{"deny":["Workflow"]}},{"a":1}]'))
    & $rulesCase 'a user file that is a list of a list' @((New-NvCarrySettings $user '[[{"permissions":{"deny":["Workflow"]}}]]'))
    & $rulesCase 'a user file that is a list of nothing' @((New-NvCarrySettings $user '[]'))
    & $rulesCase 'a user file that is a string'@((New-NvCarrySettings $user '"Workflow"'))
    & $rulesCase 'a user file that is a number' @((New-NvCarrySettings $user '5'))
    & $rulesCase 'a user file that is a folder' @((New-NvCarryFile 'home/.claude/settings.json/x.json' -Text '{}'), (New-NvCarrySettings $proj (& $perm 'deny' 'Workflow')))
    & $rulesCase 'a file with a mark of byte order' @((New-NvCarrySettings $user ([string][char]0xEF + [string][char]0xBB + [string][char]0xBF + '{"permissions":{"deny":["Workflow"]}}')))
    & $rulesCase 'a file with a comment' @((New-NvCarrySettings $user "{`"permissions`":{`"deny`":[`"Workflow`"]}} // x"))
    & $rulesCase 'a file with a comment inside' @((New-NvCarrySettings $user "{`"permissions`":{`"deny`":[`"Workflow`"]}, /* x */ `"a`":1}"))
    & $rulesCase 'a file with a trailing comma' @((New-NvCarrySettings $user '{"permissions":{"deny":["Workflow"],}}'))
    & $rulesCase 'a file with a trailing comma in a list' @((New-NvCarrySettings $user '{"permissions":{"deny":["Workflow",]}}'))
    & $rulesCase 'a file with single quotes' @((New-NvCarrySettings $user "{'permissions':{'deny':['Workflow']}}"))
    & $rulesCase 'a file with a key twice' @((New-NvCarrySettings $user '{"permissions":{"deny":["Workflow"]},"permissions":{"allow":["Workflow"]}}'))
    & $rulesCase 'a file with keys that differ in letters only' @((New-NvCarrySettings $user '{"permissions":{"deny":["Workflow"]},"Permissions":{"allow":["Workflow"]}}'))
    & $rulesCase 'a file with a name that is not a name' @((New-NvCarrySettings $user '{permissions:{"deny":["Workflow"]}}'))
    & $rulesCase 'a file with text after it' @((New-NvCarrySettings $user '{"permissions":{"deny":["Workflow"]}} x'))
    & $rulesCase 'a file with two objects' @((New-NvCarrySettings $user '{"a":1}{"permissions":{"deny":["Workflow"]}}'))
    & $rulesCase 'a file with an escape in a rule' @((New-NvCarrySettings $user '{"permissions":{"deny":["Work\u0066low"]}}'))
    & $rulesCase 'a file with a big number' @((New-NvCarrySettings $user '{"n":1e999,"permissions":{"deny":["Workflow"]}}'))
    & $rulesCase 'a file with a date' @((New-NvCarrySettings $user '{"d":"2026-09-20T10:00:03Z","permissions":{"deny":["Workflow"]}}'))
    & $rulesCase 'a file with a deep nest' @((New-NvCarrySettings $user ('{"a":' + ('[' * 30) + (']' * 30) + ',"permissions":{"deny":["Workflow"]}}')))
    & $rulesCase 'a file with unicode in it' @((New-NvCarrySettings $user '{"a":"\u00e9\ud83d\ude00","permissions":{"deny":["Workflow"]}}'))
    & $rulesCase 'a file of bytes of UTF-8' @((New-NvCarrySettings $user ('{"a":"caf' + [string][char]0xC3 + [string][char]0xA9 + '","permissions":{"deny":["Workflow"]}}')))
    & $rulesCase 'a file of bytes that are no UTF-8' @((New-NvCarrySettings $user ('{"a":"' + [string][char]0xFF + '","permissions":{"deny":["Workflow"]}}')))
    & $rulesCase 'a job with no folder' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow')), (New-NvCarrySettings $proj (& $perm 'ask' 'Workflow'))) ([ordered]@{ paths = [ordered]@{ cwd = $null } })
    & $rulesCase 'a job whose folder is not there' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow'))) ([ordered]@{ paths = [ordered]@{ cwd = 'nowhere' } })
    & $rulesCase 'a job with a home of its own' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow')), (New-NvCarrySettings 'cfg/settings.json' (& $perm 'ask' 'Workflow'))) ([ordered]@{ paths = [ordered]@{ cwd = 'proj'; home = 'cfg' } })
    & $rulesCase 'a job with a home of its own, nothing there' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow'))) ([ordered]@{ paths = [ordered]@{ cwd = 'proj'; home = 'cfg' } })
    & $rulesCase 'a job with a home of nothing' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow'))) ([ordered]@{ job = (New-NvCarryJob ([ordered]@{ home = '' })) })
    & $rulesCase 'a job with a home that is null' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow'))) ([ordered]@{ job = (New-NvCarryJob ([ordered]@{ home = $null })) })
    & $rulesCase 'a job of Codex' @((New-NvCarrySettings $user (& $perm 'deny' 'Workflow')))  ([ordered]@{ job = (New-NvCarryJob ([ordered]@{ provider = 'codex' })) })

    # --- carry: what a run carries of the chat ---
    $T = [ordered]@{
        both = 'Ultracode and max together'    # Ultracode on, max
        on = 'on at the prompt'                # Ultracode on
        level = 'max set, and used'            # max
        medium = 'med'                         # medium
        off = 'off at the prompt'              # neither
        nothing = 'nothing at all'             # nothing said
        high = 'a session-only level, used'    # high
    }
    $carryCase = {
        param($Name, $Tr, $Job = $null, $Files = @(), $Env = $null, $Cfg = $null)
        $pp = [ordered]@{ path = 'chat.jsonl'; cwd = 'proj' }
        if ($Cfg) { $pp['home'] = $Cfg }
        $o = [ordered]@{ job = (New-NvCarryJob $Job); paths = $pp; files = @((New-NvCarryFile 'chat.jsonl' -Fixture $T[$Tr])) + @($Files); effortEnv = $Env }
        New-NvCarryCase 'carry' $Name $o
    }
    $mode = { param($M) [ordered]@{ mode = $M } }
    & $carryCase 'both, a mode of nothing' 'both'
    & $carryCase 'both, default' 'both' (& $mode 'default')
    & $carryCase 'both, auto' 'both' (& $mode 'auto')
    & $carryCase 'both, auto in capitals' 'both' (& $mode 'AUTO')
    & $carryCase 'both, bypassPermissions' 'both' (& $mode 'bypassPermissions')
    & $carryCase 'both, bypassPermissions in capitals' 'both' (& $mode 'BYPASSPERMISSIONS')
    & $carryCase 'both, acceptEdits' 'both' (& $mode 'acceptEdits')
    & $carryCase 'both, plan' 'both' (& $mode 'plan')
    & $carryCase 'both, plan in capitals' 'both' (& $mode 'Plan')
    & $carryCase 'both, dontAsk' 'both' (& $mode 'dontAsk')
    & $carryCase 'both, a mode of the queue' 'both' ([ordered]@{ modeAtQueue = 'auto' })
    & $carryCase 'both, a mode and a mode of the queue' 'both' ([ordered]@{ mode = 'plan'; modeAtQueue = 'auto' })
    & $carryCase 'both, a mode of nothing and a mode of the queue' 'both' ([ordered]@{ mode = ''; modeAtQueue = 'bypassPermissions' })
    & $carryCase 'both, a mode that is a number' 'both' (& $mode 5)
    & $carryCase 'both, an allow in the user file, default' 'both' (& $mode 'default') @((New-NvCarrySettings 'home/.claude/settings.json' (& $perm 'allow' 'Workflow')))
    & $carryCase 'both, an allow in the project file, acceptEdits' 'both' (& $mode 'acceptEdits') @((New-NvCarrySettings 'proj/.claude/settings.json' (& $perm 'allow' 'Workflow(*)')))
    & $carryCase 'both, an allow of a named workflow, default' 'both' (& $mode 'default') @((New-NvCarrySettings 'home/.claude/settings.json' (& $perm 'allow' 'Workflow(x)')))
    & $carryCase 'both, an allow, plan' 'both' (& $mode 'plan') @((New-NvCarrySettings 'home/.claude/settings.json' (& $perm 'allow' 'Workflow')))
    & $carryCase 'both, an allow, auto' 'both' (& $mode 'auto') @((New-NvCarrySettings 'home/.claude/settings.json' (& $perm 'allow' 'Workflow')))
    & $carryCase 'both, a deny in the user file, auto' 'both' (& $mode 'auto') @((New-NvCarrySettings 'home/.claude/settings.json' (& $perm 'deny' 'Workflow')))
    & $carryCase 'both, a deny in the project file, bypassPermissions' 'both' (& $mode 'bypassPermissions') @((New-NvCarrySettings 'proj/.claude/settings.json' (& $perm 'deny' 'Workflow')))
    & $carryCase 'both, an ask in the local file, auto' 'both' (& $mode 'auto') @((New-NvCarrySettings 'proj/.claude/settings.local.json' (& $perm 'ask' 'Workflow')))
    & $carryCase 'both, an ask, plan' 'both' (& $mode 'plan') @((New-NvCarrySettings 'proj/.claude/settings.local.json' (& $perm 'ask' 'Workflow')))
    & $carryCase 'both, an ask, default' 'both' (& $mode 'default') @((New-NvCarrySettings 'proj/.claude/settings.local.json' (& $perm 'ask' 'Workflow')))
    & $carryCase 'both, a deny and an allow' 'both' (& $mode 'auto') @((New-NvCarrySettings 'home/.claude/settings.json' (& $perm 'allow' 'Workflow')), (New-NvCarrySettings 'proj/.claude/settings.json' (& $perm 'deny' 'Workflow')))
    & $carryCase 'both, a deny of a named workflow' 'both' (& $mode 'auto') @((New-NvCarrySettings 'home/.claude/settings.json' (& $perm 'deny' 'Workflow(x)')))
    & $carryCase 'both, a spoilt settings file, default' 'both' (& $mode 'default') @((New-NvCarrySettings 'home/.claude/settings.json' '{"permissions"'))
    & $carryCase 'both, the effort in the environment' 'both' (& $mode 'auto') @() 'high'
    & $carryCase 'both, the effort of nothing in the environment' 'both' (& $mode 'auto') @() ''
    & $carryCase 'both, the effort in the user settings' 'both' (& $mode 'auto') @((New-NvCarrySettings 'home/.claude/settings.json' '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":"low"}}'))
    & $carryCase 'both, the effort in the local settings, default' 'both' (& $mode 'default') @((New-NvCarrySettings 'proj/.claude/settings.local.json' '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":"low"}}'))
    & $carryCase 'both, the effort in the settings and a deny' 'both' (& $mode 'auto') @((New-NvCarrySettings 'home/.claude/settings.json' '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":"low"},"permissions":{"deny":["Workflow"]}}'))
    & $carryCase 'both, a home of the job and a deny in it' 'both' (& $mode 'auto') @((New-NvCarrySettings 'cfg/settings.json' (& $perm 'deny' 'Workflow')), (New-NvCarrySettings 'home/.claude/settings.json' (& $perm 'ask' 'Workflow'))) $null 'cfg'
    & $carryCase 'both, a home of the job with nothing in it' 'both' (& $mode 'default') @((New-NvCarrySettings 'home/.claude/settings.json' (& $perm 'allow' 'Workflow'))) $null 'cfg'
    & $carryCase 'both, a model of the job' 'both' ([ordered]@{ mode = 'auto'; runModel = 'opus' })
    & $carryCase 'both, a model of the job that is nothing' 'both' ([ordered]@{ mode = 'auto'; runModel = '' })
    & $carryCase 'both, a model of the job that is null' 'both' ([ordered]@{ mode = 'auto'; runModel = $null })
    & $carryCase 'both, Codex' 'both' ([ordered]@{ mode = 'auto'; provider = 'codex' })
    & $carryCase 'both, Claude in capitals' 'both' ([ordered]@{ mode = 'auto'; provider = 'CLAUDE' })
    & $carryCase 'both, no provider' 'both' ([ordered]@{ mode = 'auto'; provider = $null })
    & $carryCase 'both, a new chat that is there' 'both' ([ordered]@{ mode = 'auto'; kind = 'new' })
    & $carryCase 'both, a new chat in capitals' 'both' ([ordered]@{ mode = 'auto'; kind = 'NEW' })
    & $carryCase 'both, a job of another kind' 'both' ([ordered]@{ mode = 'auto'; kind = 'repeat' })
    & $carryCase 'on, auto' 'on' (& $mode 'auto')
    & $carryCase 'on, default' 'on' (& $mode 'default')
    & $carryCase 'on, plan' 'on' (& $mode 'plan')
    & $carryCase 'on, the effort in the environment' 'on' (& $mode 'auto') @() 'max'
    & $carryCase 'level, default' 'level' (& $mode 'default')
    & $carryCase 'level, the effort in the environment' 'level' (& $mode 'default') @() 'low'
    & $carryCase 'level, the effort in the settings' 'level' (& $mode 'default') @((New-NvCarrySettings 'home/.claude/settings.json' '{"env":{"CLAUDE_CODE_EFFORT_LEVEL":"low"}}'))
    & $carryCase 'level, a deny that holds nothing back' 'level' (& $mode 'default') @((New-NvCarrySettings 'home/.claude/settings.json' (& $perm 'deny' 'Workflow')))
    & $carryCase 'medium, auto' 'medium' (& $mode 'auto')
    & $carryCase 'high, plan' 'high' (& $mode 'plan')
    & $carryCase 'off, auto' 'off' (& $mode 'auto')
    & $carryCase 'off, a deny' 'off' (& $mode 'auto') @((New-NvCarrySettings 'home/.claude/settings.json' (& $perm 'deny' 'Workflow')))
    & $carryCase 'nothing said' 'nothing' (& $mode 'auto')
    $carryNo = { param($Name, $Job, $Files = @()) New-NvCarryCase 'carry' $Name ([ordered]@{ job = (New-NvCarryJob $Job); paths = [ordered]@{ path = 'chat.jsonl'; cwd = 'proj' }; files = @($Files); effortEnv = $null }) }
    & $carryNo 'the transcript is not there, a chat that is resumed' ([ordered]@{ mode = 'auto' })
    & $carryNo 'the transcript is not there, a new chat' ([ordered]@{ mode = 'auto'; kind = 'new' })
    & $carryNo 'the transcript is empty' ([ordered]@{ mode = 'auto' }) @((New-NvCarryFile 'chat.jsonl' -Text ''))
    & $carryNo 'the transcript is a folder, a new chat' ([ordered]@{ mode = 'auto'; kind = 'new' }) @((New-NvCarryFile 'chat.jsonl/x' -Text ''))
    New-NvCarryCase 'carry' 'a job with no path' ([ordered]@{ job = (New-NvCarryJob ([ordered]@{ mode = 'auto' })); paths = [ordered]@{ cwd = 'proj' }; files = @((New-NvCarryFile 'chat.jsonl' -Fixture $T['both'])); effortEnv = $null })
    New-NvCarryCase 'carry' 'a job with a path of nothing' ([ordered]@{ job = (New-NvCarryJob ([ordered]@{ mode = 'auto'; path = '' })); paths = [ordered]@{ cwd = 'proj' }; files = @((New-NvCarryFile 'chat.jsonl' -Fixture $T['both'])); effortEnv = $null })

    # --- held: why a run goes without Ultracode, in words ---
    $heldCase = { param($Name, $Held, $By, $In) New-NvCarryCase 'held' $Name ([ordered]@{ carry = [ordered]@{ held = $Held; heldBy = $By; ruleIn = $In } }) }
    & $heldCase 'it was not held' $null $null $null
    & $heldCase 'it was not held, a reason left' $null 'deny' 'user'
    & $heldCase 'a held of nothing' '' 'deny' 'user'
    & $heldCase 'denied in the user settings' 'auto' 'deny' 'user'
    & $heldCase 'denied in the project settings' 'default' 'deny' 'project'
    & $heldCase 'denied in the local settings' 'plan' 'deny' 'local'
    & $heldCase 'denied, in capitals' 'auto' 'DENY' 'user'
    & $heldCase 'asked in the user settings' 'auto' 'ask' 'user'
    & $heldCase 'asked in the local settings' 'default' 'ask' 'local'
    & $heldCase 'asked, plan' 'plan' 'ask' 'project'
    & $heldCase 'by the mode, default' 'default' 'mode' $null
    & $heldCase 'by the mode, acceptEdits' 'acceptEdits' 'mode' $null
    & $heldCase 'by the mode, plan' 'plan' 'mode' $null
    & $heldCase 'by the mode, plan in capitals' 'PLAN' 'mode' $null
    & $heldCase 'by the mode, a mode of capitals' 'DEFAULT' 'mode' $null
    & $heldCase 'by nothing, default' 'default' $null $null
    & $heldCase 'by nothing, plan' 'plan' $null $null
    & $heldCase 'by an allow, default' 'default' 'allow' 'user'
    & $heldCase 'denied, no file' 'auto' 'deny' $null
    & $heldCase 'asked, no file' 'auto' 'ask' ''

    # --- words: what a run carries, for its history ---
    $wordsCase = { param($Name, $Job) New-NvCarryCase 'words' $Name ([ordered]@{ job = $Job }) }
    & $wordsCase 'nothing' ([ordered]@{ provider = 'claude' })
    & $wordsCase 'Ultracode' ([ordered]@{ provider = 'claude'; ultracode = $true })
    & $wordsCase 'an effort' ([ordered]@{ provider = 'claude'; effort = 'max' })
    & $wordsCase 'both' ([ordered]@{ provider = 'claude'; ultracode = $true; effort = 'high' })
    & $wordsCase 'Ultracode that is false' ([ordered]@{ provider = 'claude'; ultracode = $false; effort = 'high' })
    & $wordsCase 'Ultracode that is null' ([ordered]@{ provider = 'claude'; ultracode = $null; effort = $null })
    & $wordsCase 'Ultracode that is the word false' ([ordered]@{ provider = 'claude'; ultracode = 'false' })
    & $wordsCase 'Ultracode that is 0' ([ordered]@{ provider = 'claude'; ultracode = 0 })
    & $wordsCase 'Ultracode that is 1' ([ordered]@{ provider = 'claude'; ultracode = 1 })
    & $wordsCase 'Ultracode that is nothing' ([ordered]@{ provider = 'claude'; ultracode = '' })
    & $wordsCase 'Ultracode that is a list of nothing' ([ordered]@{ provider = 'claude'; ultracode = @() })
    & $wordsCase 'Ultracode that is a list of false' ([ordered]@{ provider = 'claude'; ultracode = @($false) })
    & $wordsCase 'Ultracode that is a list of two falses' ([ordered]@{ provider = 'claude'; ultracode = @($false, $false) })
    & $wordsCase 'Ultracode that is an object' ([ordered]@{ provider = 'claude'; ultracode = [ordered]@{ a = 1 } })
    & $wordsCase 'an effort that is a number' ([ordered]@{ provider = 'claude'; effort = 5 })
    & $wordsCase 'an effort of nothing' ([ordered]@{ provider = 'claude'; effort = '' })
    & $wordsCase 'a model of the job, Claude' ([ordered]@{ provider = 'claude'; runModel = 'opus'; ultracode = $true; effort = 'max' })
    & $wordsCase 'no provider' ([ordered]@{ ultracode = $true })
    & $wordsCase 'Claude in capitals' ([ordered]@{ provider = 'CLAUDE'; ultracode = $true })
    & $wordsCase 'Codex, a model and an effort' ([ordered]@{ provider = 'codex'; model = 'gpt-5.6'; effortAtQueue = 'medium' })
    & $wordsCase 'Codex in capitals' ([ordered]@{ provider = 'CODEX'; model = 'gpt-5.6'; effortAtQueue = 'medium' })
    & $wordsCase 'Codex, a model' ([ordered]@{ provider = 'codex'; model = 'gpt-5.6' })
    & $wordsCase 'Codex, an effort' ([ordered]@{ provider = 'codex'; effortAtQueue = 'high' })
    & $wordsCase 'Codex, neither' ([ordered]@{ provider = 'codex' })
    & $wordsCase 'Codex, a model of the job' ([ordered]@{ provider = 'codex'; model = 'gpt-5.6'; effortAtQueue = 'medium'; runModel = 'gpt-5.5' })
    & $wordsCase 'Codex, a model of the job that is nothing' ([ordered]@{ provider = 'codex'; model = 'gpt-5.6'; runModel = '' })
    & $wordsCase 'Codex, with the Claude fields' ([ordered]@{ provider = 'codex'; ultracode = $true; effort = 'max' })
    & $wordsCase 'Codex, a model that is a number' ([ordered]@{ provider = 'codex'; model = 5; effortAtQueue = 6 })
    & $wordsCase 'Antigravity, a model of the chat' ([ordered]@{ provider = 'antigravity'; model = 'gemini-3.5-pro' })
    & $wordsCase 'Antigravity in capitals' ([ordered]@{ provider = 'ANTIGRAVITY'; model = 'gemini-3.5-pro' })
    & $wordsCase 'Antigravity, a model of the job' ([ordered]@{ provider = 'antigravity'; model = 'gemini-3.5-pro'; runModel = 'gemini-3.5-flash' })
    & $wordsCase 'Antigravity, a model of the job that is nothing' ([ordered]@{ provider = 'antigravity'; model = 'gemini-3.5-pro'; runModel = '' })
    & $wordsCase 'Antigravity, a model of the job that is null' ([ordered]@{ provider = 'antigravity'; model = 'gemini-3.5-pro'; runModel = $null })
    & $wordsCase 'Antigravity, a model of the job that is 0' ([ordered]@{ provider = 'antigravity'; model = 'gemini-3.5-pro'; runModel = 0 })
    & $wordsCase 'Antigravity, a model of the job and none of the chat' ([ordered]@{ provider = 'antigravity'; runModel = 'gemini-3.5-flash' })
    & $wordsCase 'Antigravity, neither' ([ordered]@{ provider = 'antigravity' })
    & $wordsCase 'Copilot CLI, a model of the chat' ([ordered]@{ provider = 'copilotcli'; model = 'gpt-4.1' })
    & $wordsCase 'Copilot CLI, a model of the job' ([ordered]@{ provider = 'copilotcli'; model = 'gpt-4.1'; runModel = 'gpt-5' })
    & $wordsCase 'Copilot CLI, neither' ([ordered]@{ provider = 'copilotcli' })
    & $wordsCase 'Antigravity, no effort or Ultracode' ([ordered]@{ provider = 'antigravity'; model = 'gemini-3.5-pro'; effortAtQueue = 'high'; effort = 'max'; ultracode = $true })
    & $wordsCase 'Antigravity, a model that is a number' ([ordered]@{ provider = 'antigravity'; model = 5 })

    # --- confirm: a run's carry put right by what it took ---
    $confCase = { param($Name, $Job, $Took) New-NvCarryCase 'confirm' $Name ([ordered]@{ job = $Job; took = $Took }) }
    $tk = { param($Uc, $Ef) [ordered]@{ ultracode = $Uc; effort = $Ef } }
    & $confCase 'nothing was read' ([ordered]@{ ultracode = $true; effort = 'max' }) $null
    & $confCase 'it took both' ([ordered]@{ ultracode = $true; effort = 'max' }) (& $tk $true 'max')
    & $confCase 'it took nothing, as the records say' ([ordered]@{ ultracode = $true; effort = 'max' }) (& $tk $null $null)
    & $confCase 'it did not take Ultracode' ([ordered]@{ ultracode = $true; effort = 'max' }) (& $tk $false 'max')
    & $confCase 'it did not take the level' ([ordered]@{ ultracode = $true; effort = 'max' }) (& $tk $true 'high')
    & $confCase 'it took neither' ([ordered]@{ ultracode = $true; effort = 'max' }) (& $tk $false 'high')
    & $confCase 'it took a level in capitals' ([ordered]@{ ultracode = $true; effort = 'max' }) (& $tk $true 'MAX')
    & $confCase 'no Ultracode to take, none taken' ([ordered]@{ ultracode = $null; effort = 'max' }) (& $tk $false 'max')
    & $confCase 'no Ultracode field, none taken' ([ordered]@{ effort = 'max' }) (& $tk $false 'max')
    & $confCase 'Ultracode false, none taken' ([ordered]@{ ultracode = $false; effort = 'max' }) (& $tk $false 'max')
    & $confCase 'Ultracode as a word' ([ordered]@{ ultracode = 'true'; effort = 'max' }) (& $tk $false 'max')
    & $confCase 'Ultracode as a number' ([ordered]@{ ultracode = 1 }) (& $tk $false $null)
    & $confCase 'no level to put right' ([ordered]@{ ultracode = $true; effort = $null }) (& $tk $true 'high')
    & $confCase 'no level field to put right' ([ordered]@{ ultracode = $true }) (& $tk $true 'high')
    & $confCase 'a level of nothing to put right' ([ordered]@{ ultracode = $true; effort = '' }) (& $tk $true 'high')
    & $confCase 'a level taken that is nothing' ([ordered]@{ ultracode = $true; effort = 'max' }) (& $tk $true '')
    & $confCase 'a level that is a number' ([ordered]@{ effort = 5 }) (& $tk $null '5')
    & $confCase 'a level that is a number, another taken' ([ordered]@{ effort = 5 }) (& $tk $null 'high')
    & $confCase 'a job with other fields' ([ordered]@{ id = 'j1'; provider = 'claude'; ultracode = $true; effort = 'low'; note = 'x' }) (& $tk $false 'high')
}  -Expect {
    param($In, $Name)
    return (Get-NvCarryAnswer $In $Name)
}
