# tests/sections/job-exe.ps1: dot-sourced by tests/run-tests.ps1 in its
# turn, never on its own - it uses what the runner and the sections before it set.

# --- chatq's job: chatq-cli's, against PowerShell's as recorded -----------------
Section 'chatq''s job in chatq-cli'
if (-not $suiteCli) { Write-Host '  skip  job-exe: chatq runs in chatq-cli - no -Cli <exe> given' -ForegroundColor Yellow; return }

# a data folder of this section's own, with Hangul and spaces in the root the
# exe is handed, so no other section's jobs are counted here
$jxDir = Join-Path $sb (U 'job exe \uD55C\uAE00 home')
$jxRoot = Join-Path $jxDir 'tool root'
$jxProj = Join-Path $jxDir (U '\uD504\uB85C\uC81D\uD2B8 one')
$null = New-Item -ItemType Directory -Path (Join-Path $jxRoot 'data'), $jxProj -Force

$jxWas = @{}
foreach ($n in 'ChatRoot', 'ChatqData', 'ChatqQueueDir', 'ChatqLogDir', 'ChatqSeqLockPath', 'ChatqHeldTitlesPath', 'ChatqBoardPath', 'ChatqStatePath') {
    $jxWas[$n] = Get-Variable -Name $n -Scope Script -ValueOnly
}
$jxEnv = @{ Editor = $env:CHATQ_EDITOR; Clip = $env:CHATQ_CLI_CLIPBOARD; Engine = $env:CHATQ_ENGINE_JOBS; Stop = $env:CHATQ_CLI_TEST_STOP }
# what chatq's PowerShell writer left for each case, before it was removed
$jxFrozen = (Read-ChatqJson (Join-Path $root 'tests\vectors\job-exe-ps.json')).cases
$jxMade = [System.Collections.Generic.List[string]]::new()

function Clear-JxQueue { Remove-Item -LiteralPath $script:ChatqQueueDir -Recurse -Force -EA SilentlyContinue }
function Get-JxJobs { @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter '*.json' -EA SilentlyContinue) }
# every file and folder below a folder, with what each holds
function Get-JxTree([string]$Dir) {
    @(Get-ChildItem -LiteralPath $Dir -Recurse -Force -EA SilentlyContinue | Sort-Object FullName | ForEach-Object {
            "$($_.FullName)|$(if (-not $_.PSIsContainer) { [Convert]::ToBase64String([System.IO.File]::ReadAllBytes($_.FullName)) })" }) -join "`n"
}

# What a tab does: $jxTabFile is laid over, or after, the
# prompt file. CHATQ_EDITOR is split at spaces, so these lie in the sandbox
$jxTabFile = Join-Path $sb 'jx-tab.bin'
$jxAppend = Join-Path $sb 'jx-append.cmd'
$jxReplace = Join-Path $sb 'jx-replace.cmd'
[System.IO.File]::WriteAllText($jxAppend, "@echo off`r`ntype `"%~dp0jx-tab.bin`" >> %1`r`n", $utf8)
[System.IO.File]::WriteAllText($jxReplace, "@echo off`r`ncopy /b /y `"%~dp0jx-tab.bin`" %1 > nul`r`n", $utf8)
function Set-JxTab([string]$Text) { [System.IO.File]::WriteAllText($jxTabFile, $Text, $utf8) }

# what chatq left: the record with what differs by the second blanked,
# the prompt's text, the files and the jobs.log line
function Get-JxLeft([hashtable]$A, [string]$Target) {
    $log = Join-Path $script:ChatqLogDir 'jobs.log'
    Remove-Item -LiteralPath $log -Force -EA SilentlyContinue
    Clear-JxQueue
    # -New's name is chatq's positional word too, and may be left out
    $words = @($Target | Where-Object { $_ })
    $said = (chatq @words @A 2>&1 6>&1 | Out-String -Width 4000)
    $jobs = @(Get-JxJobs)
    $left = [pscustomobject]@{ Jobs = $jobs.Count; Said = $said; Record = ''; Prompt = ''; Files = ''; Log = '' }
    if ($jobs.Count -ne 1) { return $left }
    $job = Read-ChatqJson $jobs[0].FullName
    $left.Prompt = [string](Read-ChatqPrompt $job)
    $left.Files = @(Get-ChatqAttachments $job | ForEach-Object { "$($_.Name):$($_.Length)" }) -join ','
    $left.Log = ([System.IO.File]::ReadAllText($log, $utf8).Trim() -replace '^[^#]*', '')
    $job.id = $job.createdAt = 'masked'
    # a new chat's session id is chosen at each call, and names its file
    if ($job.kind -eq 'new' -and $job.sessionId) {
        if ($job.path) { $job.path = $job.path.Replace($job.sessionId, 'masked') }
        $job.sessionId = 'masked'
    }
    if ($job.first) { $job.first = 'masked' }
    foreach ($h in $job.history) { $h.at = 'masked' }
    $left.Record = $job | ConvertTo-Json -Depth 8
    $left
}
# a job as lines no PC, run or edition changes: each value by its
# path in the record, then the prompt, the files and the jobs.log line
function Get-JxFlat($Value, [string]$At) {
    if ($null -eq $Value) { return "$At=null" }
    if ($Value -is [bool]) { return "$At=$("$Value".ToLowerInvariant())" }
    if ($Value -is [string]) { return "$At='$Value'" }
    if ($Value -is [datetime]) { return "$At='<time>'" }
    if ($Value -is [System.Collections.IList]) {
        "$At=[$($Value.Count)]"
        for ($i = 0; $i -lt $Value.Count; $i++) { Get-JxFlat $Value[$i] "$At[$i]" }
        return
    }
    if ($Value -is [System.Management.Automation.PSCustomObject]) {
        "$At={}"
        foreach ($p in $Value.PSObject.Properties) { Get-JxFlat $p.Value "$At.$($p.Name)" }
        return
    }
    "$At=$([string]::Format([cultureinfo]::InvariantCulture, '{0}', $Value))"
}
function Get-JxCanon($Left) {
    $text = @(if ($Left.Record) { Get-JxFlat ($Left.Record | ConvertFrom-Json) 'job' }) + "prompt='$($Left.Prompt)'" + "files=$($Left.Files)" + "log=$($Left.Log)"
    $text = ($text -join "`n") -replace "`r", ''
    foreach ($pair in @(, @((Get-Slug $jxProj), '<project-slug>')) + @(, @((Get-Slug $sb), '<sb-slug>')) + @(, @($sb, '<sb>')) + @(, @($sb.Replace('\', '/'), '<sb>')) + @(, @($sb.Replace(' ', '%20'), '<sb>'))) {
        $text = $text.Replace($pair[0], $pair[1])
    }
    $text = $text -replace '\d{4}-\d\d-\d\dT\d\d:\d\d(:\d\d(\.\d+)?)?(Z|[+-]\d\d:\d\d)?', '<time>'
    # the long prompt by its length and hash, so the file stays small
    $sha = [System.Security.Cryptography.SHA256]::Create()
    @($text -split "`n" | ForEach-Object {
            if ($_.Length -le 4000) { $_ } else { "long:$($_.Length):$([BitConverter]::ToString($sha.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($_))) -replace '-')" } }) -join "`n"
}
function Test-JxSame([string]$Name, [hashtable]$A, [string]$Target) {
    $rs = Get-JxLeft $A $Target
    $want = @($jxFrozen.$Name) -join "`n"
    $got = if ($rs.Jobs -eq 1) { Get-JxCanon $rs } else { '' }
    $diff = @(Compare-Object @($want -split "`n") @($got -split "`n") -CaseSensitive | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" })
    Check "chatq-cli's job is PowerShell's: $Name" ($want -and $got -ceq $want) "jobs $($rs.Jobs); <= recorded, => chatq-cli`n$($diff -join "`n")`n$($rs.Said)"
    $rs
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
    Remove-Item env:CHATQ_CLI_CLIPBOARD, env:CHATQ_CLI_TEST_STOP -EA SilentlyContinue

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
    chatindex *> $null

    $jxAtt = Join-Path $jxProj (U 'note \uD55C\uAE00.txt')
    [System.IO.File]::WriteAllText($jxAtt, 'a note', $utf8)
    $jxCardTarget = $idCard.Substring(0, 8)
    $jxBig = ((U '\uAE34 \uD504\uB86C\uD504\uD2B8 "quoted" <a> & \\ ') * 2000)
    $jxGot = @{}
    foreach ($jxCase in @(
            , @('a prompt, Hangul and quotes in it', @{ Prompt = (U '\uD55C\uAE00 "\uB530\uC634\uD45C" <b> & ''x''') }, $jxCardTarget)
            , @('a chat found by words, with -First, -Model and -Mode', @{ Prompt = 'go'; First = $true; Model = 'sonnet'; Mode = 'plan' }, 'card redesign')
            , @('-Continue', @{ Continue = $true }, $jxCardTarget)
            , @('-Every', @{ Prompt = 'again'; Every = 'daily 09:00' }, $jxCardTarget)
            , @('-WhenSpare', @{ Prompt = 'later'; WhenSpare = $true }, $jxCardTarget)
            , @('a file', @{ Prompt = 'read it'; Attach = $jxAtt }, $jxCardTarget)
            , @('a linked file', @{ Prompt = "see [the note]($($jxAtt -replace ' ', '%20'))" }, $jxCardTarget)
            , @('a prompt over 32K', @{ Prompt = $jxBig }, $jxCardTarget)
            , @('a Codex chat', @{ Prompt = 'go' }, $cxId)
            , @('a chat with no title record, no sandbox and no model, a mark held for it', @{ Prompt = 'go' }, $jxPlain)
            , @('a chat renamed by hand, a mark held for it', @{ Prompt = 'go' }, $jxNamed)
            , @('-New, named', @{ New = $jxProj; Prompt = 'build it'; Mode = 'plan'; Model = 'sonnet' }, (U '\uC0C8 chat'))
            , @('-New, named by its first line, with a file', @{ New = $jxProj; Prompt = (U '\uCCAB \uC904') + "`nand more"; Attach = $jxAtt; First = $true }, '')
            , @('a new Antigravity chat', @{ New = $jxProj; Prompt = 'go'; Provider = 'antigravity' }, 'a title')
            , @('a new Copilot CLI chat', @{ New = $jxProj; Prompt = 'go'; Provider = 'copilotcli' }, 'a title')
        )) {
        $jxGot[$jxCase[0]] = Test-JxSame $jxCase[0] $jxCase[1] $jxCase[2]
    }
    $jx = $jxGot['a chat with no title record, no sandbox and no model, a mark held for it'].Record
    Check '  its title is the held one, and its model and sandbox stay null' (
        $jx -match '"title":\s+"phone chat"' -and $jx -match '"model":\s+null' -and $jx -match '"sandbox":\s+null' -and $jx -match '"titleHeld":\s+true') $jx
    $jx = $jxGot['a chat renamed by hand, a mark held for it'].Record
    Check '  its own name stays, whatever mark is held' ($jx -match '"title":\s+"named by hand"' -and $jx -notmatch 'titleHeld') $jx

    # --- a pasted image and pasted files -----------------------------------------
    $jxPng = Join-Path $sb 'jx-clip.png'
    [System.IO.File]::WriteAllBytes($jxPng, [byte[]](0x89, 0x50, 0x4E, 0x47, 9, 9))
    foreach ($jxClip in @(
            , @('a pasted image', @{ Image = [System.IO.File]::ReadAllBytes($jxPng) }, @{ Prompt = 'look'; Paste = $true })
            , @('pasted files', @{ Files = @($jxAtt) }, @{ Prompt = 'look'; Paste = $true })
            , @('pasted text as the prompt', @{ Text = (U 'from the clipboard \uD55C') }, @{ Paste = $true })
        )) {
        $jxSet = $jxClip[1]
        Set-CliClipboard @jxSet
        try { $null = Test-JxSame $jxClip[0] $jxClip[2] $jxCardTarget }
        finally { Clear-CliClipboard }
    }

    # --- the editor's paths -----------------------------------------------------
    $jxRepo = Join-Path $jxDir 'repo'
    $null = New-Item -ItemType Directory -Path $jxRepo -Force
    $env:CHATQ_EDITOR = $jxAppend
    foreach ($jxCase in @(
            , @('a prompt', @{}, $jxCardTarget, (U '\uD55C\uAE00 "from" the <tab> &'))
            , @('-Every and -WhenSpare', @{ Every = 'daily 09:00'; WhenSpare = $true }, $jxCardTarget, 'again')
            , @('a file and -First', @{ Attach = $jxAtt; First = $true }, $jxCardTarget, 'read it')
            , @('a linked file', @{}, $jxCardTarget, "see [the note]($($jxAtt -replace ' ', '%20'))")
            , @('a chat with no title record, a mark held for it', @{}, $jxPlain, 'go')
            , @('-New, named, -Mode and -WhenSpare', @{ New = $jxProj; Mode = 'plan'; WhenSpare = $true }, (U '\uC0C8 chat'), 'build it')
            , @('-New, named by its first line', @{ New = $jxProj }, '', ((U '\uCCAB \uC904') + "`nand more"))
            , @('a new Copilot CLI chat', @{ New = $jxProj; Provider = 'copilotcli' }, 'a title', 'go')
        )) {
        Set-JxTab $jxCase[3]
        $null = Test-JxSame "from the editor, $($jxCase[0])" $jxCase[1] $jxCase[2]
    }
    # the job is made as the tab closes, not as it opened: a tab may be open
    # for an hour, and -First goes by when the job came
    $jxSlow = Join-Path $sb 'jx-slow.cmd'
    [System.IO.File]::WriteAllText($jxSlow, "@echo off`r`npowershell -NoProfile -Command `"Start-Sleep -Seconds 3; [DateTime]::UtcNow.ToString('o') | Set-Content -LiteralPath '%~dp0jx-closed.txt'`"`r`ntype `"%~dp0jx-tab.bin`" >> %1`r`n", $utf8)
    $env:CHATQ_EDITOR = $jxSlow
    Set-JxTab 'go'
    foreach ($A in @(@{ First = $true }, @{ First = $true; New = $jxProj })) {
        Clear-JxQueue
        $words = if ($A.New) { 'a title' } else { $jxCardTarget }
        $null = chatq $words @A 6>&1 2>&1
        $jx = @(Get-ChatqJobs)
        $jxShut = (ConvertTo-ChatqDate (Get-Content -LiteralPath (Join-Path $sb 'jx-closed.txt') -Raw).Trim())
        Check "a job from the editor$(if ($A.New) { ', -New' }) is made, and put first, as the tab closes" (
            $jx.Count -eq 1 -and $jxShut -and (ConvertTo-ChatqDate $jx[0].createdAt) -ge $jxShut -and (ConvertTo-ChatqDate $jx[0].first) -ge $jxShut) "closed $jxShut`n$($jx | ConvertTo-Json -Depth 5)"
    }
    # a tab saved in another encoding: the text is the same, and the file the
    # watcher will read is UTF-8 by then
    $env:CHATQ_EDITOR = $jxReplace
    foreach ($jxEnc in @(
            , @('UTF-16 with its mark', [System.Text.Encoding]::Unicode)
            , @('UTF-16 big-endian with its mark', [System.Text.Encoding]::BigEndianUnicode)
            , @('UTF-8 with its mark', [System.Text.UTF8Encoding]::new($true))
        )) {
        [System.IO.File]::WriteAllText($jxTabFile, (U 'a tab \uD55C\uAE00'), $jxEnc[1])
        $jx = Get-JxLeft @{} $jxCardTarget
        Check "a tab saved as $($jxEnc[0]): queued as written" ($jx.Jobs -eq 1 -and $jx.Prompt -ceq (U 'a tab \uD55C\uAE00')) "jobs $($jx.Jobs): '$($jx.Prompt)' $($jx.Said)"
    }
    # a NUL is no text: refused, and nothing of the job stays behind it
    [System.IO.File]::WriteAllBytes($jxTabFile, [byte[]](0x61, 0x00, 0x62))
    $jx = Get-JxLeft @{} $jxCardTarget
    Check 'a tab holding no text: refused, no job' ($jx.Jobs -eq 0 -and $jx.Said -like '*nothing queued*') "jobs $($jx.Jobs): $($jx.Said)"
    $env:CHATQ_EDITOR = $jxAppend
    Set-JxTab ''
    $jx = Get-JxLeft @{} $jxCardTarget
    Check 'the editor cancelled: no job, no file, no folder' ($jx.Jobs -eq 0 -and $jx.Said -like '*cancelled*' -and -not (Get-JxTree $script:ChatqQueueDir)) "$($jx.Said)`n$(Get-JxTree $script:ChatqQueueDir)"

    # a link whose path is not surely read as PowerShell read it goes as
    # written, and that is said - typed, and from the tab
    $jxOdd = 'see [it](con.txt)'
    Set-JxTab $jxOdd
    foreach ($A in @(@{ Prompt = $jxOdd }, @{})) {
        $jx = Get-JxLeft $A $jxCardTarget
        Check "a link chatq cannot take in$(if (-not $A.Count) { ', from the editor' }): queued as written, and said" (
            $jx.Jobs -eq 1 -and $jx.Prompt -ceq $jxOdd -and $jx.Said -like '*links go as written*') "jobs $($jx.Jobs): '$($jx.Prompt)' $($jx.Said)"
    }

    # --- -WhatIf writes nothing ---------------------------------------------------
    Set-JxTab 'go'
    Clear-JxQueue
    $null = chatq $jxCardTarget -Prompt 'one job first' 6>&1 2>&1
    $jxBefore = Get-JxTree $script:ChatqData
    $jxSaid = foreach ($A in @(@{ Prompt = 'go' }, @{ Prompt = 'go'; Attach = $jxAtt }, @{}, @{ Prompt = 'go'; New = $jxProj }, @{ Prompt = 'go'; New = $jxProj; Provider = 'copilotcli' })) {
        $words = if ($A.ContainsKey('New')) { 'a title' } else { $jxCardTarget }
        (chatq $words @A -WhatIf 6>&1 2>&1 | Out-String -Width 4000)
    }
    $jxAfter = Get-JxTree $script:ChatqData
    Check '-WhatIf, with a file, the editor or a new chat: not one byte under data/ changes' (
        $jxBefore -ceq $jxAfter -and @($jxSaid | Where-Object { $_ -like '*-WhatIf: nothing queued*' }).Count -eq 5) "$($jxSaid -join "`n")"

    # --- chatq-cli ended part way -------------------------------------------------
    # between the attachment and the job file: the editor's tab is open, and
    # ends the chatq-cli that opened it - its own parent's parent, no other
    Clear-JxQueue
    $jxKill = Join-Path $sb 'jx-kill.cmd'
    [System.IO.File]::WriteAllText((Join-Path $sb 'jx-kill.ps1'), @'
$p = Get-CimInstance Win32_Process -Filter "ProcessId=$PID"
for ($i = 0; $p -and $i -lt 4; $i++) {
    $p = Get-CimInstance Win32_Process -Filter "ProcessId=$($p.ParentProcessId)"
    if ($p.Name -eq 'chatq-cli.exe') { Stop-Process -Id $p.ProcessId -Force; break }
}
'@, $utf8)
    [System.IO.File]::WriteAllText($jxKill, "@echo off`r`npowershell -NoProfile -ExecutionPolicy Bypass -File `"%~dp0jx-kill.ps1`"`r`n", $utf8)
    $env:CHATQ_EDITOR = $jxKill
    $null = chatq $jxCardTarget -Attach $jxAtt 6>&1 2>&1
    $jxCode = $LASTEXITCODE
    $jxHalf = Get-JxTree $script:ChatqQueueDir
    $jxList = (chatqlist 6>&1 2>&1 | Out-String -Width 4000)
    Check 'ended with the files in and no job file: no job, and chatqlist shows none' (
        $jxCode -ne 0 -and $jxHalf -like '*note*' -and -not @(Get-JxJobs) -and -not @(Get-ChatqJobs) -and $jxList -notmatch '(?m)^\s*\d+\s') "exit $jxCode`n$jxHalf`n$jxList"
    Remove-Item env:CHATQ_EDITOR
    $null = chatq $jxCardTarget -Prompt 'after the half one' 6>&1 2>&1
    $jx = @(Get-ChatqJobs)
    Check 'and the next chatq queues one job, under a number of its own' ($jx.Count -eq 1 -and $jx[0].seq -gt 1 -and (Read-ChatqPrompt $jx[0]) -ceq 'after the half one') "$($jx | ConvertTo-Json)"
    # between the job file and the wake
    Clear-JxQueue
    $env:CHATQ_CLI_TEST_STOP = 'before-wake'
    $null = chatq $jxCardTarget -Prompt 'stopped before the wake' 6>&1 2>&1
    $jxCode = $LASTEXITCODE
    Remove-Item env:CHATQ_CLI_TEST_STOP
    $jx = @(Get-ChatqJobs)
    $jxList = (chatqlist 6>&1 2>&1 | Out-String -Width 4000)
    Check 'ended with the job file written and no watcher woken: the job is whole, and listed once' (
        $jxCode -eq 99 -and $jx.Count -eq 1 -and $jx[0].state -eq 'queued' -and (Read-ChatqPrompt $jx[0]) -ceq 'stopped before the wake' -and
        @([regex]::Matches($jxList, "(?m)^\s*$($jx[0].seq)\s")).Count -eq 1) "exit $jxCode`n$jxList"

    # --- a refusal ------------------------------------------------------------------
    # held open by another, it passes chatq's look and cannot be copied
    Clear-JxQueue
    $jxHeld = [System.IO.File]::Open($jxAtt, 'Open', 'Read', 'None')
    try { $jx = Get-JxLeft @{ Prompt = 'go'; Attach = $jxAtt } $jxCardTarget } finally { $jxHeld.Dispose() }
    Check 'a file that cannot be copied: said, exit 1, no job' ($jx.Jobs -eq 0 -and $LASTEXITCODE -eq 1 -and $jx.Said -like '*nothing queued*') "exit ${LASTEXITCODE}: $($jx.Said)"
}
finally {
    foreach ($n in $jxWas.Keys) { Set-Variable -Name $n -Value $jxWas[$n] -Scope Script }
    $env:CHATQ_EDITOR = $jxEnv.Editor
    $env:CHATQ_CLI_CLIPBOARD = $jxEnv.Clip
    $env:CHATQ_ENGINE_JOBS = $jxEnv.Engine
    $env:CHATQ_CLI_TEST_STOP = $jxEnv.Stop
    foreach ($f in $jxMade) { Remove-Item -LiteralPath $f -Force -EA SilentlyContinue }
}
