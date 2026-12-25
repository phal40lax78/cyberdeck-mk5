# tests/vectors/ask-pending.ps1: native/vectors/ask-pending.json.
# The question a chat's transcript is waiting on: the real Get-ChatqPendingAsk
# (src/ask.ps1) over input.file, written as run-live.ps1's Write-NvRlFile writes
# a transcript (lines joined by input.file.eol, a line a string or a recipe
# {head, repeat, count, tail}, an optional BOM first), in the zone Korea Standard
# Time (+9). A null input.file is a path with no file.
# -> {found, toolUseId, at (UTC, ms), mode, questions: [{t, h, m, o: [{l, d}]}],
# rawQuestions: how many questions the parsed input holds}. found false: the
# rest is null or empty. Read by native/crates/chatq-core/tests/ask_pending_vectors.rs,
# which gives chatq_core::askpending the same files.
#
# A line PowerShell reads though it is not strict JSON is no case: native
# parses strictly, so the line is skipped (native/SPEC.md 5.5.6 D3). A duplicate
# key and a byte-order mark inside a line are cases, to pin what each
# PowerShell makes of them. Claude writes its times with a Z, so a time with
# no zone is no case (Deferred: DEFERRED.md "Dates past the shapes the
# vectors pin"), nor are two keys that differ only in case.

function Get-NvApQuestionsView($Qs) {
    return , @(foreach ($q in @($Qs)) {
            [ordered]@{ t = [string]$q.t; h = [string]$q.h; m = [bool]$q.m; o = @(foreach ($o in @($q.o)) { [ordered]@{ l = [string]$o.l; d = [string]$o.d } }) }
        })
}

function New-NvApCase {
    param([string]$Name, $Lines, $Extra = $null, [switch]$NoFile)
    $f = if ($NoFile) { $null } else { New-NvRlFile $script:NvRlId $Lines $Extra }
    return [ordered]@{ name = $Name; input = [ordered]@{ file = $f } }
}

Register-NvVector -Name 'ask-pending' -About 'Get-ChatqPendingAsk (src/ask.ps1) over input.file as a Claude transcript, the zone Korea Standard Time: the newest AskUserQuestion call that is not a side chat''s, with no tool_result for it and no typed prompt after it, from the last 1 MB (4 MB when that holds no assistant record). -> {found, toolUseId, at (UTC, ms), mode, questions: [{t, h, m, o: [{l, d}]}], rawQuestions}. Rust: chatq_core::askpending' -Cases {
    $ts = '2026-10-15T03:00:10.000Z'
    $q1 = '[{"question":"Which one?","header":"Pick","multiSelect":false,"options":[{"label":"A","description":"first"},{"label":"B","description":"second"}]}]'
    $q2 = '[{"question":"One?","options":[{"label":"x"}]},{"question":"Two?","multiSelect":true,"options":[{"label":"y"},{"label":"z"}]}]'
    # an assistant record with one AskUserQuestion block; $x goes after "type"
    $ask = { param($id = 'toolu_01', $q = $q1, $at = $ts, $x = '') '{"type":"assistant"' + $x + $(if ($at) { ',"timestamp":"' + $at + '"' } else { '' }) + ',"message":{"role":"assistant","content":[{"type":"tool_use","id":"' + $id + '","name":"AskUserQuestion","input":{"questions":' + $q + '}}]}}' }
    $user = { param($t, $x = '') '{"type":"user"' + $x + ',"timestamp":"' + $ts + '","message":{"role":"user","content":"' + $t + '"}}' }
    $mode = { param($m) '{"type":"user","permissionMode":"' + $m + '","timestamp":"' + $ts + '","message":{"role":"user","content":"x"}}' }
    $result = { param($id = 'toolu_01', $type = '"type":"tool_result"') '{"type":"user","timestamp":"' + $ts + '","message":{"role":"user","content":[{' + $type + ',"tool_use_id":"' + $id + '","content":"A"}]}}' }
    $asst = { param($t) '{"type":"assistant","timestamp":"' + $ts + '","message":{"role":"assistant","content":[{"type":"text","text":"' + $t + '"}]}}' }
    $pad = { param($n) [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = $n; tail = '"}' } }
    $c = { param($n, $lines, $extra = $null) New-NvApCase $n $lines $extra }

    & $c 'an open call' @((& $user 'go'), (& $ask))
    & $c 'two questions, in order' @((& $ask 'toolu_02' $q2))
    & $c 'the permission mode of the tail' @((& $mode 'plan'), (& $ask))
    & $c 'the last permission mode of the tail' @((& $mode 'plan'), (& $mode 'auto'), (& $ask))
    & $c 'a permission mode spaced after the colon' @('{"type":"user","permissionMode": "acceptEdits","message":{"role":"user","content":"x"}}', (& $ask))
    & $c 'no permission mode' @((& $ask))
    & $c 'answered by its tool result' @((& $ask), (& $result))
    & $c 'a tool result of another call' @((& $ask), (& $result 'toolu_99'))
    & $c 'a tool result with a spaced type is not seen' @((& $ask), (& $result 'toolu_01' '"type": "tool_result"'))
    & $c 'a prompt typed after it' @((& $ask), (& $user 'never mind'))
    & $c 'a prompt in blocks after it' @((& $ask), '{"type":"user","timestamp":"2026-10-15T03:00:10.000Z","message":{"role":"user","content":[{"type":"text","text":"carry on"}]}}')
    & $c 'a meta record after it is no prompt' @((& $ask), (& $user 'caveat' ',"isMeta":true'))
    & $c 'a side chat''s prompt after it is no prompt' @((& $ask), (& $user 'aside' ',"isSidechain":true'))
    & $c 'a tool result of another call after it is no prompt' @((& $ask), (& $result 'toolu_99'), (& $asst 'working'))
    & $c 'a prompt before it' @((& $user 'go'), (& $ask))
    & $c 'a side chat''s call is passed over' @((& $ask 'toolu_01'), (& $ask 'toolu_02' $q1 $ts ',"isSidechain":true'))
    & $c 'a side chat''s call alone' @((& $ask 'toolu_02' $q1 $ts ',"isSidechain":true'))
    & $c 'a side chat flag written as text' @((& $ask 'toolu_02' $q1 $ts ',"isSidechain":"true"'))
    & $c 'a side chat flag that is false' @((& $ask 'toolu_02' $q1 $ts ',"isSidechain":false'))
    & $c 'the newest call is the one' @((& $ask 'toolu_01'), (& $ask 'toolu_02' $q2))
    & $c 'the newest call answered, the older one open' @((& $ask 'toolu_01'), (& $ask 'toolu_02' $q2), (& $result 'toolu_02'))
    & $c 'the older call answered, the newest open' @((& $ask 'toolu_01'), (& $result 'toolu_01'), (& $ask 'toolu_02' $q2))
    & $c 'two blocks in one record: the last' @('{"type":"assistant","timestamp":"' + $ts + '","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_a","name":"AskUserQuestion","input":{"questions":' + $q1 + '}},{"type":"text","text":"hm"},{"type":"tool_use","id":"toolu_b","name":"AskUserQuestion","input":{"questions":' + $q2 + '}}]}}')
    & $c 'another tool whose line names the question tool' @('{"type":"assistant","timestamp":"' + $ts + '","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_a","name":"Bash","input":{"command":"echo \"AskUserQuestion\""}}]}}')
    & $c 'the tool name in another case' @('{"type":"assistant","timestamp":"' + $ts + '","message":{"role":"assistant","content":[{"type":"text","text":"\"AskUserQuestion\""},{"type":"tool_use","id":"toolu_a","name":"askuserquestion","input":{"questions":' + $q1 + '}}]}}')
    & $c 'the block type in another case' @('{"type":"assistant","timestamp":"' + $ts + '","message":{"role":"assistant","content":[{"type":"Tool_Use","id":"toolu_a","name":"AskUserQuestion","input":{"questions":' + $q1 + '}}]}}')
    & $c 'a record with no message' @('{"type":"assistant","note":"AskUserQuestion"}')
    & $c 'a record whose message is null' @('{"type":"assistant","message":null,"note":"AskUserQuestion"}')
    & $c 'a record whose content is one block' @('{"type":"assistant","timestamp":"' + $ts + '","message":{"role":"assistant","content":{"type":"tool_use","id":"toolu_a","name":"AskUserQuestion","input":{"questions":' + $q1 + '}}}}')
    & $c 'a call with no id is never answered' @((& $ask '' $q1), (& $result ''))
    & $c 'a call with no input' @('{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_a","name":"AskUserQuestion"}]}}')
    & $c 'a call with no questions' @((& $ask 'toolu_01' '[]'))
    & $c 'a call whose questions are one object' @((& $ask 'toolu_01' '{"question":"Q?","options":[{"label":"A"}]}'))
    & $c 'no time on the record' @((& $ask 'toolu_01' $q1 ''))
    & $c 'a time that is no time' @((& $ask 'toolu_01' $q1 'never'))
    & $c 'a time with an offset' @((& $ask 'toolu_01' $q1 '2026-10-15T12:00:10.000+09:00'))
    & $c 'a line that is not JSON is passed over' @((& $ask 'toolu_01'), '{"type":"assistant", "AskUserQuestion" broken')
    & $c 'a line that is cut' @((& $ask 'toolu_01'), '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"AskUserQuestion","id":"toolu_02","input":{"questions":[{"quest')
    & $c 'the spaced type key is not looked at' @('{"type": "assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_a","name":"AskUserQuestion","input":{"questions":' + $q1 + '}}]}}')
    & $c 'Hangul and escapes in the questions' @((& $ask 'toolu_01' ('[{"question":"' + [char]0xD55C + ' \"x\"\n","header":"' + [char]0xD55C + '","options":[{"label":"' + [char]0xE9 + '","description":"a/b"}]}]')))
    & $c 'a time as a label' @((& $ask 'toolu_01' '[{"question":"Q?","options":[{"label":"2026-10-15T12:00:00Z","description":"2026-10-15"}]}]'))
    & $c 'CRLF line ends' @((& $user 'x'), (& $ask)) @{ eol = "`r`n" }
    & $c 'no final line end' @((& $user 'x'), (& $ask)) @{ noFinalEol = $true }
    & $c 'a byte-order mark first in the file' @((& $ask)) @{ bom = $true }
    & $c 'a byte-order mark first in the file, an older call before the newest' @((& $ask 'toolu_01'), (& $ask 'toolu_02' $q2)) @{ bom = $true }
    & $c 'a byte-order mark first in a line' @((& $ask 'toolu_01'), ([string][char]0xFEFF + (& $ask 'toolu_02' $q2)))
    & $c 'a byte-order mark inside a line, after the brace' @((& $ask 'toolu_01'), ('{' + [char]0xFEFF + (& $ask 'toolu_02' $q2).Substring(1)))
    & $c 'a byte-order mark inside a question' @((& $ask 'toolu_01' ('[{"question":"a' + [char]0xFEFF + 'b","options":[{"label":"A"}]}]')))
    & $c 'a byte-order mark inside a line that is a prompt after the call' @((& $ask), ('{"type":"user",' + [char]0xFEFF + '"timestamp":"' + $ts + '","message":{"role":"user","content":"hi"}}'))
    & $c 'a lone surrogate escape in the record' @((& $ask 'toolu_01' $q1 $ts ',"note":"cut \ud83d here"'))
    & $c 'a lone low surrogate escape, and a pair, in the record' @((& $ask 'toolu_01' $q1 $ts ',"note":"\ude00 and \ud83d\ude00"'))
    & $c 'a duplicate key in the record' @((& $ask 'toolu_01' $q1 $ts ',"timestamp":"2026-10-15T04:00:10.000Z"'))
    & $c 'a duplicate type key' @((& $ask 'toolu_01' $q1 $ts ',"type":"user"'))
    & $c 'a duplicate type key, the assistant last' @('{"type":"user","type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_a","name":"AskUserQuestion","input":{"questions":' + $q1 + '}}]}}')
    & $c 'a duplicate key in a question' @((& $ask 'toolu_01' '[{"question":"First?","question":"Second?","options":[{"label":"A"}]}]'))
    & $c 'a duplicate key in a block' @('{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_a","id":"toolu_b","name":"AskUserQuestion","input":{"questions":' + $q1 + '}}]}}')
    & $c 'keys in other case' @('{"type":"assistant","Message":{"role":"assistant","Content":[{"Type":"tool_use","Id":"toolu_a","Name":"AskUserQuestion","Input":{"Questions":' + $q1 + '}}]}}')
    & $c 'an empty transcript' @()
    New-NvApCase 'no file' @() -NoFile
    & $c 'only blank lines' @('', '', '')
    & $c 'a call past the first 1 MB, with an assistant record after it' @((& $ask), (& $pad 1500000), (& $asst 'later'))
    & $c 'a call past the first 1 MB, nothing assistant after it' @((& $ask), (& $pad 1500000))
    & $c 'a call past the first 1 MB, found in 4 MB, answered' @((& $ask), (& $result), (& $pad 1500000))
    & $c 'a call past the first 1 MB, with the mode before it' @((& $mode 'plan'), (& $ask), (& $pad 1500000))
    & $c 'a call past the last 4 MB' @((& $ask), (& $pad 4500000))
    & $c 'a call just inside the first 1 MB' @((& $pad 1500000), (& $ask))
    & $c 'a call in the cut first line of the 1 MB tail' @([ordered]@{ head = '{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_big","name":"AskUserQuestion","input":{"questions":[{"question":"Q?","options":[{"label":"A","description":"'; repeat = 'd'; count = 1300000; tail = '"}]}]}}]}}' })
    & $c 'a call whose description passes 1 MB, read whole in 4 MB' @((& $user 'x'), [ordered]@{ head = '{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_big","name":"AskUserQuestion","input":{"questions":[{"question":"Q?","options":[{"label":"A","description":"'; repeat = 'd'; count = 1300000; tail = '"}]}]}}]}}' })
} -Expect {
    param($In, $Name)
    Use-NvTimeZone $script:NvRlZone {
        Use-NvRlWorld $Name {
            param($data)
            $script:ChatqAskCache = @{}
            $path = if ($null -eq $In.file) { Join-Path (Join-Path (Join-Path (Join-Path $data 'claude') 'projects') 'D--work-proj') 'gone.jsonl' } else { Write-NvRlFile $data $In.file }
            $p = Get-ChatqPendingAsk $path
            if (-not $p) { return [ordered]@{ found = $false; toolUseId = $null; at = $null; mode = $null; questions = @(); rawQuestions = 0 } }
            $raw = Get-ChatField $p.Raw 'questions'
            return [ordered]@{
                found = $true; toolUseId = [string]$p.ToolUseId
                at = $(if ($p.At) { ([datetime]$p.At).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fff', $script:NvInv) + 'Z' } else { $null })
                mode = $(if ($null -eq $p.Mode) { $null } else { [string]$p.Mode })
                questions = (Get-NvApQuestionsView $p.Questions)
                rawQuestions = @($raw | Where-Object { $_ }).Count
            }
        }
    }
}
