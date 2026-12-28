# tests/vectors/jobs-editor.ps1: native/vectors/jobs-editor.json - the two
# halves of an editor job (src/commands.ps1): New-ChatqJobSlot, then, once the
# tab is closed, New-ChatqJobRecord with Set-ChatqProp and Register-ChatqJob.
# Rust: chatq-core's jobstore::take_slot and jobstore::register_job
# (`chatqd job slot` and `register`), read by
# native/crates/chatq-core/tests/jobs_editor_vectors.rs.
#
# An input is: zone, utcOffsetMinutes, now; the queue folder it starts with
# (files {name, text}) and heldTitles; row, info, kind (prompt or new), title
# (New-ChatqJobSlot's, empty for the row's own), rule, set (pairs, in order:
# Set-ChatqProp's calls) and typed, first, notBefore. Then what happens while
# the tab is open: copied {name, text}, files put in the job's folder; text,
# what is written after the header, with a UTF-8 mark first where bom is true;
# repick, {row, file}: the chat the prompt picked again, and the name the
# prompt file is renamed to (which Get-ChatqPromptFileName must give).
#
# The answer is {slot: {seq, id, file, header}, job, prompt, queue, log,
# files, missed}: job is the .json read back, prompt the prompt file after
# the links are synced, queue every file and folder under data/queue (a folder
# with a slash), log jobs.log's lines with their stamps cut off.

function New-NvJobsEditorCase {
    param([Parameter(Mandatory)][string]$Name, [string]$Zone = 'Korea Standard Time', $Files, $HeldTitles, $Row,
        [string]$Kind = 'prompt', [string]$Title = '', [string]$Rule = 'exact', $Set, [string]$Typed = '', [switch]$First,
        [string]$NotBefore, $Copied, [string]$Text = 'Please fix the build.', [switch]$Bom, $Repick)
    $r = [ordered]@{
        provider = 'claude'; id = '0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001'; title = 'Fix the build'; titled = 'first message'
        group = 'D--work-proj'; path = 'C:\Users\x\.claude\projects\D--work-proj\0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001.jsonl'
        when = '2026-10-19T18:00:00.0000000+09:00'
    }
    if ($Row) { foreach ($k in @($Row.Keys)) { $r[$k] = $Row[$k] } }
    $in = [ordered]@{ zone = $Zone; utcOffsetMinutes = $(if ($Zone -eq 'UTC') { 0 } else { 540 }); now = '2026-10-19T20:30:15.2500000Z' }
    if ($Files) { $in['files'] = @($Files) }
    if ($HeldTitles) { $in['heldTitles'] = [string]$HeldTitles }
    $in['row'] = $r
    $in['info'] = [ordered]@{ cwd = 'D:\work\proj'; mode = 'default'; model = 'claude-opus-4-1' }
    $in['kind'] = $Kind
    $in['title'] = $Title
    $in['rule'] = $Rule
    if ($Set) { $in['set'] = @($Set) }
    $in['typed'] = $Typed
    if ($First) { $in['first'] = $true }
    if ($NotBefore) { $in['notBefore'] = $NotBefore }
    if ($Copied) { $in['copied'] = @($Copied) }
    $in['text'] = $Text
    if ($Bom) { $in['bom'] = $true }
    if ($Repick) { $in['repick'] = $Repick }
    return [ordered]@{ name = $Name; input = $in }
}

Register-NvVector -Name 'jobs-editor' -About 'The editor''s two halves of a job (src/commands.ps1): New-ChatqJobSlot, and after the tab New-ChatqJobRecord, Set-ChatqProp and Register-ChatqJob. input: the clock, the queue folder it starts with (files), heldTitles, row, info, kind, title (the slot''s), rule, set (pairs), typed, first, notBefore; then copied (files put in the job''s folder), text (written after the header), bom, and repick {row, file}. expect: {slot: {seq, id, file, header}; job: the .json read back; prompt: the prompt file''s text; queue: every file and folder under data/queue, sorted ordinally, a folder with a slash; log: jobs.log''s lines, stamps cut; files (name, length) and missed, as Register-ChatqJob answers}. Rust: jobstore::take_slot and register_job' -Cases {
    $shot = [ordered]@{ name = 'shot.png'; text = 'pretend png' }
    New-NvJobsEditorCase 'a plain prompt'
    New-NvJobsEditorCase 'a plain prompt, UTC' -Zone 'UTC' -Text "two`r`nlines"
    New-NvJobsEditorCase 'an orphan prompt file holds its number' -Files ([ordered]@{ name = '#4 Fix the build.md'; text = 'x' })
    New-NvJobsEditorCase 'a file copied in first' -Copied ([ordered]@{ name = 'notes.txt'; text = 'abc' })
    New-NvJobsEditorCase 'a link to a file in the queue folder' -Files $shot -Text 'see ![the shot](shot.png) here'
    New-NvJobsEditorCase 'a link to a file that is not there' -Text 'see ![the shot](gone.png) here'
    New-NvJobsEditorCase 'a prompt with a UTF-8 mark and a link' -Bom -Files $shot -Text 'see ![the shot](shot.png)'
    New-NvJobsEditorCase 'a chat picked again, the prompt file renamed' -Rule 'contains/relevance' -Typed 'fix' -Repick ([ordered]@{
            row = [ordered]@{ provider = 'claude'; id = '9d9d5678-0c0c-40c0-80c0-0c0c0c0c0002'; title = 'The release notes'; titled = 'auto'
                group = 'D--work-other'; path = 'C:\Users\x\.claude\projects\D--work-other\9d9d5678-0c0c-40c0-80c0-0c0c0c0c0002.jsonl'
                when = '2026-10-18T10:00:00.0000000+09:00' }
            file = '#1 The release notes.md' })
    New-NvJobsEditorCase 'a new chat with a name and a worktree' -Kind 'new' -Title 'a new chat in proj' -Rule 'new' `
        -Row ([ordered]@{ title = 'Please fix the build'; path = $null; when = $null }) `
        -Set @(@('whenSpare', 30), @('worktree', [ordered]@{ from = 'D:\work\proj'; repo = 'D:\work\proj'; sub = '' }))
    New-NvJobsEditorCase 'a held chat is given no neutral title' -Row ([ordered]@{ titled = 'first message' }) `
        -HeldTitles '{"0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001":{"title":"phone chat","at":"2026-10-19T00:00:00.0000000Z"}}'
    New-NvJobsEditorCase 'every and whenSpare, first and notBefore' -First -NotBefore '2026-10-20T01:00:00.0000000Z' `
        -Set @(@('every', 'daily 09:00'), @('whenSpare', 45))
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    $q = $script:ChatqQueueDir
    if (Get-NvHas $In 'files') {
        $null = New-Item -ItemType Directory -Path $q -Force
        foreach ($f in @($In.files)) { [IO.File]::WriteAllBytes((Join-Path $q ([string]$f.name)), [byte[]]$script:NvUtf8.GetBytes([string]$f.text)) }
    }
    if (Get-NvHas $In 'heldTitles') { [IO.File]::WriteAllBytes($script:ChatqHeldTitlesPath, [byte[]]$script:NvUtf8.GetBytes([string]$In.heldTitles)) }
    $rowOf = {
        param($r)
        [pscustomobject]@{
            Provider = [string]$r.provider; Id = [string]$r.id; Title = [string]$r.title; Titled = [string]$r.titled
            Group = [string]$r.group; Path = $(if ($null -ne $r.path) { [string]$r.path } else { $null })
            When = $(if ($null -ne $r.when) { [string]$r.when } else { $null })
        }
    }
    $info = @{ Cwd = [string]$In.info.cwd; Mode = [string]$In.info.mode; Model = [string]$In.info.model; Sandbox = $null; Network = $false; Effort = $null; SandboxUnknown = $null }
    Use-NvCulture 'en-US' {
        Use-NvTimeZone ([string]$In.zone) {
            Use-NvClock ([string]$In.now) {
                $row = & $rowOf $In.row
                $slot = New-ChatqJobSlot $row ([string]$In.title)
                $taken = [ordered]@{ seq = $slot.Seq; id = $slot.Id; file = $slot.File; header = $slot.Header }
                foreach ($f in @($In.copied)) { if ($f) { [IO.File]::WriteAllBytes((Join-Path $slot.Dir ([string]$f.name)), [byte[]]$script:NvUtf8.GetBytes([string]$f.text)) } }
                $enc = New-Object System.Text.UTF8Encoding ([bool]$In.bom)
                [IO.File]::WriteAllText($slot.Path, $slot.Header + [string]$In.text, $enc)
                if (Get-NvHas $In 'repick') {
                    $row = & $rowOf $In.repick.row
                    $file = Get-ChatqPromptFileName $slot.Seq $row.Title -Own $slot.File
                    if ($file -cne [string]$In.repick.file) { throw "the re-picked prompt file is '$file', not '$($In.repick.file)'" }
                    Move-Item -LiteralPath $slot.Path -Destination (Join-Path $q $file) -Force
                    $slot.File = $file; $slot.Path = Join-Path $q $file
                }
                $how = @{ Kind = [string]$In.kind; Rule = [string]$In.rule; Typed = [string]$In.typed; First = [bool]$In.first; JobHome = $null }
                if ([string]$In.kind -ceq 'new') { $how['Title'] = $row.Title }
                if (Get-NvHas $In 'notBefore') { $how['NotBefore'] = ConvertTo-ChatqDate $In.notBefore }
                $job = New-ChatqJobRecord $slot $row $info @how
                foreach ($pair in @($In.set)) { if ($pair) { Set-ChatqProp $job ([string]$pair[0]) $pair[1] } }
                $reg = Register-ChatqJob $job
                $lp = Join-Path $script:ChatqLogDir 'jobs.log'
                $log = @([IO.File]::ReadAllText($lp, $script:NvUtf8).Split("`n") | Where-Object { $_ } |
                        ForEach-Object { [regex]::Replace($_, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') })
                $root = [IO.Path]::GetFullPath($q).TrimEnd('\', '/')
                $names = [string[]]@(Get-ChildItem -LiteralPath $q -Recurse -Force | ForEach-Object {
                        $_.FullName.Substring($root.Length + 1).Replace('\', '/') + $(if ($_.PSIsContainer) { '/' } else { '' }) })
                [Array]::Sort($names, [StringComparer]::Ordinal)
                [ordered]@{
                    slot = $taken
                    job = Read-NvJson ([IO.File]::ReadAllText((Join-Path $q "$($slot.Id).json"), $script:NvUtf8))
                    prompt = [IO.File]::ReadAllText($slot.Path, $script:NvUtf8)
                    queue = @($names)
                    log = @($log)
                    files = @(foreach ($f in @($reg.Files)) { if ($f) { [ordered]@{ name = [string]$f.Name; length = [long]$f.Length } } })
                    missed = @(foreach ($x in @($reg.Missed)) { if ($x) { [string]$x } })
                }
            }
        }
    }
}
