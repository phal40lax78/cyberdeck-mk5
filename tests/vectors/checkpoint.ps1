# tests/vectors/checkpoint.ps1: native/vectors/checkpoint.json.
# The text a continue sends:
# the real Get-ChatqContinuePrompt of input.job, over the transcript
# input.file, at input.now. The chat's checkpoint note, if it wrote one before
# it was cut off (Get-ChatqCheckpointNote), is quoted in it; the job's own
# fields say which transcript: input.job.path is 'file:<id>' (the file input.file
# is written as), 'missing' (a path with no file) or null. Read by
# native/crates/chatq-core/tests/checkpoint_vectors.rs, which gives
# chatq_core::checkpoint the same files.
#
# The world is run-live.ps1's: Korea Standard Time (+9), an empty data/ of
# the case's own, files written as its Write-NvRlFile writes them (lines
# joined by input eol, a line a string or a recipe {head, repeat, count,
# tail}), and its helpers, which this file reads.
# -> {text, noteAt}: the text, and the note's time as the start's log line
# gives it (HH:mm, local) or null.

function New-NvCheckpointCase {
    param([string]$Name, $Lines, [string]$Provider = 'claude', $Path = 'file', $Extra = $null, [string]$Now = '2026-10-15T09:00:00.000Z')
    $job = [ordered]@{ provider = $Provider; path = $(if ($Path -eq 'file') { "file:$($script:NvRlId)" } else { $Path }) }
    return [ordered]@{ name = $Name; input = [ordered]@{ job = $job; file = (New-NvRlFile $script:NvRlId $Lines $Extra); now = $Now } }
}

Register-NvVector -Name 'checkpoint' -About 'Get-ChatqContinuePrompt (src/queue.ps1) and the Get-ChatqCheckpointNote it reads, over input.file as input.job''s transcript, at input.now, the zone Korea Standard Time: a continue''s text with the checkpoint note quoted where the chat wrote one before it was cut off, else the plain text. -> {text, noteAt (HH:mm local or null)}. Rust: chatq_core::checkpoint' -Cases {
    $ts = '2026-10-15T03:00:10.000Z'
    $mark = '[chatq checkpoint]'
    $user = { param($t, $at = $ts, $x = '') '{"type":"user","timestamp":"' + $at + '"' + $x + ',"message":{"role":"user","content":"' + $t + '"}}' }
    $userList = { param($t, $at = $ts) '{"type":"user","timestamp":"' + $at + '","message":{"role":"user","content":[{"type":"text","text":"' + $t + '"}]}}' }
    $toolResult = { param($t, $at = $ts) '{"type":"user","timestamp":"' + $at + '","message":{"role":"user","content":[{"type":"tool_result","content":"' + $t + '"}]}}' }
    $asst = { param($t, $at = $ts, $x = '') '{"type":"assistant","timestamp":"' + $at + '"' + $x + ',"message":{"role":"assistant","content":[{"type":"text","text":"' + $t + '"}]}}' }
    $note = { param($body, $at = $ts, $x = '') & $asst ($mark + '\n' + $body) $at $x }
    $c = { param($n, $lines, $provider = 'claude', $path = 'file', $extra = $null, $now = '2026-10-15T09:00:00.000Z') New-NvCheckpointCase $n $lines $provider $path $extra $now }

    & $c 'a note the chat wrote' @((& $user 'fix the build'), (& $note 'task: the build. next: run the tests'))
    & $c 'no note' @((& $user 'fix the build'), (& $asst 'done'))
    & $c 'an empty transcript' @()
    & $c 'a note from another day says the day' @((& $user 'x'), (& $note 'on another day' '2026-10-13T03:00:10.000Z'))
    & $c 'a note from the day before' @((& $user 'x'), (& $note 'yesterday' '2026-10-14T03:00:10.000Z'))
    & $c 'a typed prompt after the note ends the walk' @((& $note 'stale'), (& $user 'carry on'))
    & $c 'a typed prompt in blocks after the note' @((& $note 'stale'), (& $userList 'carry on'))
    & $c 'a tool result after the note is no prompt' @((& $note 'still good'), (& $toolResult ('quoting ' + $mark)))
    & $c 'a meta record after the note is no prompt' @((& $note 'still good'), (& $user 'caveat' $ts ',"isMeta":true'))
    & $c 'a side chat''s prompt after the note is no prompt' @((& $note 'still good'), (& $user 'aside' $ts ',"isSidechain":true'))
    & $c 'a user record that holds the mark' @((& $user ('a ' + $mark + ' in a user record')))
    & $c 'a side chat''s note is passed over' @((& $note 'the chat''s own' '2026-10-15T02:00:00.000Z'), (& $note 'a side chat' $ts ',"isSidechain":true'))
    & $c 'the last of two notes' @((& $note 'first' '2026-10-15T02:00:00.000Z'), (& $asst 'work'), (& $note 'second'))
    & $c 'a note of the mark alone is none' @((& $user 'x'), (& $asst $mark))
    & $c 'a note of the mark and white space is none' @((& $user 'x'), (& $asst ($mark + '\n  \n')))
    & $c 'the mark inside the text is no note' @((& $user 'x'), (& $asst ('see ' + $mark + ' above')))
    & $c 'white space before the mark' @((& $user 'x'), (& $asst ('\n  ' + $mark + '\n the task ')))
    & $c 'the mark in capitals is no mark' @((& $user 'x'), (& $asst ('[CHATQ CHECKPOINT]\nthe task')))
    & $c 'the text after a first block' @((& $user 'x'), ('{"type":"assistant","timestamp":"' + $ts + '","message":{"role":"assistant","content":[{"type":"thinking","thinking":"hm"},{"type":"text","text":"intro"},{"type":"text","text":"' + $mark + '\nthe second block"}]}}'))
    & $c 'content that is a string' @((& $user 'x'), ('{"type":"assistant","timestamp":"' + $ts + '","message":{"role":"assistant","content":"' + $mark + '\nas a string"}}'))
    & $c 'a record with no time' @((& $user 'x'), ('{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"' + $mark + '\nno time"}]}}'))
    & $c 'a time that is no time' @((& $user 'x'), (& $note 'odd time' 'never'))
    & $c 'a record with no message' @((& $user 'x'), ('{"type":"assistant","note":"' + $mark + '"}'))
    & $c 'a line that is not JSON' @((& $note 'before'), ('not json "type":"assistant" ' + $mark))
    & $c 'a note of 2000 characters' @((& $note ('n' * 2000)))
    & $c 'a note of 2100 characters is cut' @((& $note ('n' * 2100)))
    & $c 'a cut that would split an emoji' @((& $note (('n' * 1998) + [char]0xD83D + [char]0xDE00 + ('m' * 100))))
    & $c 'a cut after white space' @((& $note ((('n' * 1980) + (' ' * 30)) + ('m' * 100))))
    & $c 'the spaced type key is not looked at' @((& $user 'x'), '{"type": "assistant","message":{"role":"assistant","content":[{"type":"text","text":"[chatq checkpoint]\nspaced"}]}}')
    & $c 'a Codex chat takes the plain text' @((& $user 'x'), (& $note 'a note')) 'codex'
    & $c 'a provider in capitals' @((& $user 'x'), (& $note 'a note')) 'Claude'
    & $c 'no path' @() 'claude' $null
    & $c 'a path with no file' @() 'claude' 'missing'
    & $c 'CRLF line ends' @((& $user 'x'), (& $note 'crlf')) 'claude' 'file' @{ eol = "`r`n" }
    & $c 'no final line end' @((& $user 'x'), (& $note 'no end')) 'claude' 'file' @{ noFinalEol = $true }
    & $c 'a note inside the last 4 MB' @((& $user 'x'), (& $note 'near'), [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = 1000000; tail = '"}' })
    & $c 'a note past the last 4 MB' @((& $user 'x'), (& $note 'far'), [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = 4500000; tail = '"}' })
    & $c 'a note in the cut first line of the tail' @([ordered]@{ head = '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"[chatq checkpoint]\nbig '; repeat = 'y'; count = 4500000; tail = '"}]}}' })
} -Expect {
    param($In, $Name)
    Use-NvTimeZone $script:NvRlZone {
        Use-NvRlWorld $Name {
            param($data)
            $job = [ordered]@{ provider = [string]$In.job.provider; path = $(if ($null -eq $In.job.path) { $null } else { [string](Resolve-NvRlJobPath $data $In.job.path) }) }
            if ($In.job.path -is [string] -and $In.job.path.StartsWith('file:')) { $null = Write-NvRlFile $data $In.file }
            $got = Use-NvClock ([string]$In.now) { Get-ChatqContinuePrompt ([pscustomobject]$job) }
            return [ordered]@{ text = [string]$got.Text; noteAt = $(if ($got.NoteAt) { ([datetime]$got.NoteAt).ToString('HH:mm', $script:NvInv) } else { $null }) }
        }
    }
}
