# A job for a chat from the phone, an alert reply's prompt: New-ChatqPhoneJob
# and the New-ChatqJob under it, over a chat already picked. Loaded by
# tests\vectors.ps1.

function New-NvPhoneJobCase([string]$Name, $More) {
    $in = [ordered]@{
        text = 'fix it'
        row = [ordered]@{ id = '0a1b2c3d-0000-4000-8000-000000000001'; provider = 'claude'; title = 'Fix the build' }
        info = [ordered]@{ cwd = 'C:\work\app'; mode = $null; sandbox = $null }
        cap = 'keep'; mode = ''; ownIfLower = $false; queued = @(); env = [ordered]@{}
    }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return ([ordered]@{ name = $Name; input = $in })
}

function Get-NvPhoneJobRow([string]$Provider) {
    return [ordered]@{ id = '0a1b2c3d-0000-4000-8000-000000000001'; provider = $Provider; title = 'Fix the build' }
}

function Get-NvPhoneJobInfo($Mode, $Sandbox) {
    return [ordered]@{ cwd = 'C:\work\app'; mode = $Mode; sandbox = $Sandbox }
}

function Get-NvPhoneJobQueued([string]$State, [string]$Prompt, $More) {
    $j = [ordered]@{ id = '20261015-100000-ab12'; seq = 4; state = $State; kind = 'prompt'; provider = 'claude'; sessionId = '0a1b2c3d-0000-4000-8000-000000000001'; prompt = $Prompt }
    if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
    return $j
}

function Get-NvPhoneJobText($Text) {
    # a string, or {unit, n}: n times it, unit astral for U+1F600
    if ($Text -is [string]) { return $Text }
    $u = if ([string]$Text.unit -eq 'astral') { [string][char]0xD83D + [string][char]0xDE00 } else { [string]$Text.unit }
    return ($u * [int]$Text.n)
}

function Invoke-NvPhoneJob($In) {
    $null = Enter-NvData 'phone-job'
    $vars = 'CLAUDE_CONFIG_DIR', 'CODEX_HOME', 'COPILOT_HOME'
    $was = @{}
    foreach ($n in $vars) { $was[$n] = [Environment]::GetEnvironmentVariable($n) }
    try {
        foreach ($n in $vars) {
            Remove-Item "env:$n" -EA SilentlyContinue
            if ($In.env.$n) { Set-Item "env:$n" ([string]$In.env.$n) }
        }
        # shadows the tool's own for what is called from here
        function Get-ChatqJobInfo {
            param($Row)
            return [pscustomobject]@{ Cwd = $In.info.cwd; Mode = $In.info.mode; Model = $null; Sandbox = $In.info.sandbox; Network = $false; Error = $In.info.error }
        }
        New-ChatqDir $script:ChatqQueueDir
        foreach ($q in @($In.queued)) {
            if (-not $q) { continue }
            $job = [ordered]@{ id = $q.id; seq = $q.seq; state = $q.state; kind = $q.kind; provider = $q.provider; sessionId = $q.sessionId; promptFile = "$($q.id).md"; history = @() }
            [System.IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir "$($q.id).json"), (ConvertTo-NvJson $job), $script:NvUtf8)
            [System.IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir "$($q.id).md"), [string]$q.prompt, $script:NvUtf8)
        }
        $row = [pscustomobject]@{ Id = $In.row.id; Provider = [string]$In.row.provider; Title = [string]$In.row.title; Titled = $null; Group = 'app'; Path = ''; When = $null }
        $how = @{ Row = $row; Text = (Get-NvPhoneJobText $In.text); Cap = [string]$In.cap; Noun = 'reply'; Mode = [string]$In.mode; OwnIfLower = [bool]$In.ownIfLower }
        if (Get-NvHas $In 'home') { $how['JobHome'] = $In.home }
        $made = New-ChatqPhoneJob @how
        if ($made.Error) { return ([ordered]@{ refused = $true }) }
        $j = Read-NvJson ([System.IO.File]::ReadAllText((Join-Path $script:ChatqQueueDir "$($made.Job.id).json")))
        $out = [ordered]@{ mode = $j.mode; home = $j.home; rule = $j.rule; kind = $j.kind; title = $j.title; sandbox = $j.sandbox; note = [string]$made.Note }
        $prompt = [string](Read-ChatqPrompt $j)
        if ($prompt.Length -gt 200) { $out['promptUnits'] = $prompt.Length } else { $out['prompt'] = $prompt }
        return $out
    }
    finally {
        foreach ($n in $vars) {
            Remove-Item "env:$n" -EA SilentlyContinue
            if ($was[$n]) { Set-Item "env:$n" $was[$n] }
        }
        Exit-NvData
    }
}

Register-NvVector -Name 'phone-job' -About ('New-ChatqPhoneJob (src/phone-board.ps1) for a prompt, down to the job New-ChatqJob ' +
    'writes: text (or {unit, n}), the row, what Get-ChatqJobInfo says of the chat (info), reply.maxMode (cap), the old job''s ' +
    'mode and ownIfLower, the jobs already in the queue, home (absent: the environment''s; null: the default one) and the ' +
    'environment''s config dirs. The answer: refused, or the job''s mode, home, rule, kind, title, sandbox and prompt ' +
    '(promptUnits: its UTF-16 length, where long) and the words about the mode. Rust: phonejob') -Cases {
    # --- the text --------------------------------------------------------------
    New-NvPhoneJobCase 'a prompt'
    New-NvPhoneJobCase 'empty' ([ordered]@{ text = '' })
    New-NvPhoneJobCase 'spaces and line ends only' ([ordered]@{ text = "  `r`n `t " })
    New-NvPhoneJobCase '8000 characters' ([ordered]@{ text = [ordered]@{ unit = 'x'; n = 8000 } })
    New-NvPhoneJobCase '8001 characters' ([ordered]@{ text = [ordered]@{ unit = 'x'; n = 8001 } })
    New-NvPhoneJobCase '8000 units outside the BMP' ([ordered]@{ text = [ordered]@{ unit = 'astral'; n = 4000 } })
    New-NvPhoneJobCase '8002 units outside the BMP' ([ordered]@{ text = [ordered]@{ unit = 'astral'; n = 4001 } })
    New-NvPhoneJobCase 'spaces around it' ([ordered]@{ text = '  fix it  ' })
    New-NvPhoneJobCase 'a link' ([ordered]@{ text = 'see [the log](C:\work\app\build.log)' })
    # --- the same words still to run -------------------------------------------
    New-NvPhoneJobCase 'the same words queued' ([ordered]@{ queued = @(, (Get-NvPhoneJobQueued 'queued' 'fix it')) })
    New-NvPhoneJobCase 'the same words running' ([ordered]@{ queued = @(, (Get-NvPhoneJobQueued 'running' 'fix it')) })
    New-NvPhoneJobCase 'the same words, run' ([ordered]@{ queued = @(, (Get-NvPhoneJobQueued 'done' 'fix it')) })
    New-NvPhoneJobCase 'the same words in a continue' ([ordered]@{ queued = @(, (Get-NvPhoneJobQueued 'queued' 'fix it' ([ordered]@{ kind = 'continue' }))) })
    New-NvPhoneJobCase 'the same words for another chat' ([ordered]@{ queued = @(, (Get-NvPhoneJobQueued 'queued' 'fix it' ([ordered]@{ sessionId = 's-2' }))) })
    New-NvPhoneJobCase 'the same words for another tool' ([ordered]@{ queued = @(, (Get-NvPhoneJobQueued 'queued' 'fix it' ([ordered]@{ provider = 'codex' }))) })
    New-NvPhoneJobCase 'the words but for their case' ([ordered]@{ queued = @(, (Get-NvPhoneJobQueued 'queued' 'Fix it')) })
    New-NvPhoneJobCase 'the same words with spaces around them' ([ordered]@{ text = " fix it`n"; queued = @(, (Get-NvPhoneJobQueued 'queued' 'fix it')) })
    # --- the chat --------------------------------------------------------------
    New-NvPhoneJobCase 'a chat that will not read' ([ordered]@{ info = [ordered]@{ cwd = $null; error = 'the folder is gone' } })
    New-NvPhoneJobCase 'a tool that takes no prompt' ([ordered]@{ row = (Get-NvPhoneJobRow 'gemini') })
    # --- a Claude chat's mode --------------------------------------------------
    foreach ($cap in 'keep', 'plan', 'default', 'acceptEdits', 'bypassPermissions') {
        foreach ($own in $null, 'plan', 'acceptEdits', 'bypassPermissions') {
            New-NvPhoneJobCase "cap $cap, the chat in $(if ($own) { $own } else { 'no mode' })" ([ordered]@{ cap = $cap; info = (Get-NvPhoneJobInfo $own $null) })
        }
    }
    New-NvPhoneJobCase 'no cap named' ([ordered]@{ cap = ''; info = (Get-NvPhoneJobInfo 'bypassPermissions' $null) })
    New-NvPhoneJobCase 'the old job''s mode' ([ordered]@{ mode = 'acceptEdits'; info = (Get-NvPhoneJobInfo 'plan' $null) })
    New-NvPhoneJobCase 'the chat''s own, lower' ([ordered]@{ mode = 'acceptEdits'; ownIfLower = $true; info = (Get-NvPhoneJobInfo 'plan' $null) })
    New-NvPhoneJobCase 'the chat''s own, higher' ([ordered]@{ mode = 'plan'; ownIfLower = $true; info = (Get-NvPhoneJobInfo 'bypassPermissions' $null) })
    New-NvPhoneJobCase 'the chat''s own, none' ([ordered]@{ mode = 'acceptEdits'; ownIfLower = $true })
    New-NvPhoneJobCase 'the old job''s mode over the cap' ([ordered]@{ mode = 'bypassPermissions'; cap = 'acceptEdits' })
    New-NvPhoneJobCase 'a mode off the ladder' ([ordered]@{ mode = 'sideways' })
    New-NvPhoneJobCase 'a mode off the ladder, capped' ([ordered]@{ mode = 'sideways'; cap = 'default' })
    New-NvPhoneJobCase 'a sandbox word for a Claude chat' ([ordered]@{ mode = 'read-only' })
    foreach ($cap in 'keep', 'plan', 'default', 'acceptEdits') {
        New-NvPhoneJobCase "Copilot CLI, cap $cap" ([ordered]@{ row = (Get-NvPhoneJobRow 'copilotcli'); cap = $cap; info = (Get-NvPhoneJobInfo 'bypassPermissions' $null) })
    }
    New-NvPhoneJobCase 'Antigravity, capped' ([ordered]@{ row = (Get-NvPhoneJobRow 'antigravity'); cap = 'plan' })
    # --- a Codex chat's sandbox ------------------------------------------------
    $codex = Get-NvPhoneJobRow 'codex'
    foreach ($cap in 'keep', 'plan', 'acceptEdits') {
        foreach ($own in $null, 'read-only', 'workspace-write', 'danger-full-access') {
            New-NvPhoneJobCase "codex, cap $cap, the chat in $(if ($own) { $own } else { 'no sandbox' })" ([ordered]@{ row = $codex; cap = $cap; info = (Get-NvPhoneJobInfo $null $own) })
        }
    }
    New-NvPhoneJobCase 'codex, the old job''s sandbox' ([ordered]@{ row = $codex; mode = 'read-only'; info = (Get-NvPhoneJobInfo $null 'danger-full-access') })
    New-NvPhoneJobCase 'codex, the chat''s own, lower' ([ordered]@{ row = $codex; mode = 'danger-full-access'; ownIfLower = $true; info = (Get-NvPhoneJobInfo $null 'read-only') })
    New-NvPhoneJobCase 'codex, the chat''s own, higher' ([ordered]@{ row = $codex; mode = 'read-only'; ownIfLower = $true; info = (Get-NvPhoneJobInfo $null 'danger-full-access') })
    New-NvPhoneJobCase 'codex, a wider pick capped' ([ordered]@{ row = $codex; mode = 'danger-full-access'; cap = 'acceptEdits'; info = (Get-NvPhoneJobInfo $null 'read-only') })
    New-NvPhoneJobCase 'codex, a Claude mode stored' ([ordered]@{ row = $codex; mode = 'acceptEdits'; info = (Get-NvPhoneJobInfo $null 'read-only') })
    # --- where the chat lives --------------------------------------------------
    $env = [ordered]@{ CLAUDE_CONFIG_DIR = 'C:\cfg\claude'; CODEX_HOME = 'C:\cfg\codex'; COPILOT_HOME = 'C:\cfg\copilot' }
    foreach ($p in 'claude', 'codex', 'copilotcli', 'antigravity') {
        New-NvPhoneJobCase "home left out, $p" ([ordered]@{ row = (Get-NvPhoneJobRow $p); env = $env })
    }
    New-NvPhoneJobCase 'home left out, nothing set'
    New-NvPhoneJobCase 'the default home, one set' ([ordered]@{ home = $null; env = $env })
    New-NvPhoneJobCase 'a home given' ([ordered]@{ home = 'D:\other'; env = $env })
    New-NvPhoneJobCase 'an empty home' ([ordered]@{ home = ''; env = $env })
} -Expect {
    param($In, $Name)
    Use-NvCulture 'en-US' { $script:NvPhoneJobAnswer = Invoke-NvPhoneJob $In }
    return $script:NvPhoneJobAnswer
}
