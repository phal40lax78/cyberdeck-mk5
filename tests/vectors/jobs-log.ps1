# tests/vectors/jobs-log.ps1: native/vectors/jobs-log.json - what the console's
# Log and Reply views show of a run: the entries Get-ChatqLogEntries
# (src/commands.ps1) reads out of data/logs/<id>.jsonl, called directly with
# -MaxBytes as the console gives it (2 MB). Rust: chatq-core's
# joblog::entries_at, read by native/crates/chatq-core/tests/jobs_log_vectors.rs.
#
# input: file ('log': written from parts; 'missing': no file; 'folder': a
# folder where the log should be), max (-MaxBytes; 0 = not given) and parts,
# the file's bytes in order - {text, repeat} (UTF-8, no mark) or {hex,
# repeat}. A part repeats so a file of megabytes is a few lines here.
# answer: {entries: [{type, text}]}: init, denied, text, tool, result and
# error, as the function gives them.
#
# The cases are the function's own branches: every kind of entry in all
# three CLIs' words (agy's: a string `event`, a step's text joined from its
# fragments, no time on its result, a Claude stream_event line kept Claude's), what a field may hold (missing, null, a list, a number, an
# object), the lines it passes over (the user's own, in any case; empty;
# over 1 MB, at 1 MB exactly kept), the lines that are no JSON, a file with a
# mark, in CRLF, cut in the middle of a character or a line, and the tail:
# -MaxBytes smaller than the file, the file just under, at and over 2 MB,
# the first line of a tail dropped even when the tail begins on a line
# start, lines across the 40 KB pieces the PowerShell reads in.
#
# Left out, with the reason:
# - a reply that is only an ISO date: pwsh 7 reads it as a DateTime and the
#   reply comes out in the PC's culture's date form; the port keeps the text;
# - a "duration_ms" FromMilliseconds refuses: a string that is no number, a
#   number past a TimeSpan (the edge is one ms apart in the two .NETs: 5.1
#   throws at -922337203685477 ms and takes -922337203685476.5, pwsh 7 takes
#   the first; a Rust unit test pins both), a list
#   of several (a top-level list of results), an object, and `true` (5.1 reads
#   1 ms, pwsh 7 finds no overload). The method call throws a statement-
#   terminating error: a caller with a try (this harness has one) gets the
#   throw out of the function, a caller with none gets the result made with
#   no time. The port does the second, as the chatqlog command does; a
#   Rust unit test holds it. A string of "1,500" or "0x10" is left out for
#   the same reason in one edition; the port reads no time for them;
# - a lone surrogate in a line: not a bytes question (a \uD800 escape is
#   read as U+FFFD by both, and json-compat.json pins that).

function New-NvJlPart([string]$Text, [int]$Repeat = 1) { [ordered]@{ text = $Text; repeat = $Repeat } }
function New-NvJlHexPart([string]$Hex, [int]$Repeat = 1) { [ordered]@{ hex = $Hex; repeat = $Repeat } }
function New-NvJlLine([string]$Json, [string]$Eol = "`n") { New-NvJlPart ($Json + $Eol) }
function New-NvJlErr([string]$Msg, [string]$Eol = "`n") { New-NvJlLine ('{"type":"error","message":"' + $Msg + '"}') $Eol }

function New-NvJlCase([string]$Label, $Parts, [int64]$Max = 0, [string]$File = 'log') {
    [ordered]@{ name = $Label; input = [ordered]@{ file = $File; max = $Max; parts = @($Parts) } }
}

function New-NvJlOne([string]$Label, [string]$Json, [string]$Eol = "`n") {
    New-NvJlCase $Label @(, (New-NvJlLine $Json $Eol))
}

function New-NvJlFill([int]$Count, [string]$Ch = 'x') {
    # $Count characters of $Ch as parts: 1 KB pieces and the rest
    $q = [int][math]::Floor($Count / 1024)
    $r = $Count - $q * 1024
    $p = @()
    if ($q -gt 0) { $p += New-NvJlPart ($Ch * 1024) $q }
    if ($r -gt 0) { $p += New-NvJlPart ($Ch * $r) }
    return $p
}

function New-NvJlUserPad([int]$Bytes) {
    # a user's line of exactly $Bytes bytes with its newline
    $p = @(New-NvJlPart '{"type":"user","p":"')
    $p += New-NvJlFill ($Bytes - 23)
    $p += New-NvJlPart ('"}' + "`n")
    return $p
}

function New-NvJlSized([int]$Content, [string]$Eol = "`n") {
    # an error line "big" whose bytes, before the line end, are $Content
    $pre = '{"type":"error","message":"big","pad":"'
    $p = @(New-NvJlPart $pre)
    $p += New-NvJlFill ($Content - $pre.Length - 2)
    $p += New-NvJlPart ('"}' + $Eol)
    return $p
}

Register-NvVector -Name 'jobs-log' -About 'Get-ChatqLogEntries (src/commands.ps1) over data/logs/<id>.jsonl: the entries of a run (init, denied, text, tool, result, error) out of Claude''s, Codex''s and Antigravity''s stream lines (agy: a string event, a step''s text joined from its fragments), what it passes over (the user''s lines, empty ones, lines over 1 MB, lines that are no JSON), the tail -MaxBytes reads (its first line dropped), a byte-order mark, CRLF, and bytes cut or invalid. input: file (log | missing | folder), max (-MaxBytes, 0 = none), parts ({text|hex, repeat}, the file''s bytes). expect: {entries: [{type, text}]}. Rust: joblog::entries_at' -Cases {
    $hangul = U '\ud55c\uae00'
    $smile = U '\ud83d\ude00'

    # --- the file ----------------------------------------------------------------
    New-NvJlCase 'a missing log' @() -File 'missing'
    New-NvJlCase 'a folder where the log should be' @() -File 'folder'
    New-NvJlCase 'an empty log' @()
    New-NvJlCase 'a log of one newline' @(New-NvJlPart "`n")
    New-NvJlCase 'a log of blank lines' @(New-NvJlPart "`n`n`r`n`n")
    New-NvJlCase 'a log of a mark alone' @(New-NvJlHexPart 'EFBBBF')
    New-NvJlCase 'a log of a mark and a newline' @(New-NvJlHexPart 'EFBBBF0A')
    New-NvJlCase 'a log of two bytes of a mark' @(New-NvJlHexPart 'EFBB')

    # --- Claude: system ----------------------------------------------------------
    New-NvJlOne 'init, every field' '{"type":"system","subtype":"init","session_id":"s-1","model":"claude-opus-4","permissionMode":"acceptEdits","claude_code_version":"2.1.5","tools":["Bash"]}'
    New-NvJlOne 'init, no field' '{"type":"system","subtype":"init"}'
    New-NvJlOne 'init, fields null' '{"type":"system","subtype":"init","session_id":null,"model":null,"permissionMode":null,"claude_code_version":null}'
    New-NvJlOne 'init, fields of other kinds' '{"type":"system","subtype":"init","session_id":12,"model":true,"permissionMode":1.5,"claude_code_version":["a","b"]}'
    New-NvJlOne 'init, a field that is an object' '{"type":"system","subtype":"init","session_id":{"a":1},"model":{},"permissionMode":[],"claude_code_version":[[1],[2,3]]}'
    New-NvJlOne 'init, subtype in capitals' '{"type":"system","subtype":"INIT","model":"m"}'
    New-NvJlOne 'init, names in capitals' '{"TYPE":"SYSTEM","SUBTYPE":"init","Model":"m","MODEL2":"x"}'
    New-NvJlOne 'init, subtype a list' '{"type":"system","subtype":["init","other"],"model":"m"}'
    New-NvJlOne 'init, subtype true' '{"type":"system","subtype":true,"model":"m"}'
    New-NvJlOne 'init, Hangul' ('{"type":"system","subtype":"init","model":"' + $hangul + '","session_id":"' + $smile + '"}')
    New-NvJlOne 'system, no subtype' '{"type":"system","model":"m"}'
    New-NvJlOne 'system, another subtype' '{"type":"system","subtype":"api_retry","attempt":1}'
    New-NvJlOne 'permission_denied' '{"type":"system","subtype":"permission_denied","tool_name":"Bash"}'
    New-NvJlOne 'permission_denied, no tool' '{"type":"system","subtype":"permission_denied"}'
    New-NvJlOne 'permission_denied, a list of tools' '{"type":"system","subtype":"permission_denied","tool_name":["Bash","Edit"]}'
    New-NvJlOne 'permission_denied, a number' '{"type":"system","subtype":"permission_denied","tool_name":7}'

    # --- Claude: assistant -------------------------------------------------------
    New-NvJlOne 'a reply' '{"type":"assistant","message":{"content":[{"type":"text","text":"Done."}]}}'
    New-NvJlOne 'a reply of two blocks' '{"type":"assistant","message":{"content":[{"type":"text","text":"One."},{"type":"text","text":"Two."}]}}'
    New-NvJlOne 'a reply with a new line' '{"type":"assistant","message":{"content":[{"type":"text","text":"a\nb\r\nc"}]}}'
    New-NvJlOne 'a reply in Hangul and an astral' ('{"type":"assistant","message":{"content":[{"type":"text","text":"' + $hangul + ' ' + $smile + '"}]}}')
    New-NvJlOne 'a reply, escapes' '{"type":"assistant","message":{"content":[{"type":"text","text":"tab\there \u00e9 \ud83d\ude00 \"q\" \\ \/"}]}}'
    New-NvJlOne 'a reply, no text' '{"type":"assistant","message":{"content":[{"type":"text"}]}}'
    New-NvJlOne 'a reply, empty text' '{"type":"assistant","message":{"content":[{"type":"text","text":""}]}}'
    New-NvJlOne 'a reply, null text' '{"type":"assistant","message":{"content":[{"type":"text","text":null}]}}'
    New-NvJlOne 'a reply, text 0' '{"type":"assistant","message":{"content":[{"type":"text","text":0}]}}'
    New-NvJlOne 'a reply, text a number' '{"type":"assistant","message":{"content":[{"type":"text","text":42}]}}'
    New-NvJlOne 'a reply, text a double' '{"type":"assistant","message":{"content":[{"type":"text","text":1.50}]}}'
    New-NvJlOne 'a reply, text true' '{"type":"assistant","message":{"content":[{"type":"text","text":true}]}}'
    New-NvJlOne 'a reply, text false' '{"type":"assistant","message":{"content":[{"type":"text","text":false}]}}'
    New-NvJlOne 'a reply, text a list' '{"type":"assistant","message":{"content":[{"type":"text","text":["a","b"]}]}}'
    New-NvJlOne 'a reply, text an object' '{"type":"assistant","message":{"content":[{"type":"text","text":{"a":1,"b":"x"}}]}}'
    New-NvJlOne 'a reply, type in capitals' '{"type":"ASSISTANT","message":{"content":[{"type":"TEXT","text":"Hi"}]}}'
    New-NvJlOne 'a reply, block type true' '{"type":"assistant","message":{"content":[{"type":true,"text":"Hi"}]}}'
    New-NvJlOne 'a reply, block type a list' '{"type":"assistant","message":{"content":[{"type":["text","tool_use"],"text":"Hi","name":"N","input":{"command":"c"}}]}}'
    New-NvJlOne 'a reply, no content' '{"type":"assistant","message":{}}'
    New-NvJlOne 'a reply, no message' '{"type":"assistant"}'
    New-NvJlOne 'a reply, content null' '{"type":"assistant","message":{"content":null}}'
    New-NvJlOne 'a reply, content empty' '{"type":"assistant","message":{"content":[]}}'
    New-NvJlOne 'a reply, content a string' '{"type":"assistant","message":{"content":"plain"}}'
    New-NvJlOne 'a reply, content an object' '{"type":"assistant","message":{"content":{"type":"text","text":"solo"}}}'
    New-NvJlOne 'a reply, content a list in a list' '{"type":"assistant","message":{"content":[[{"type":"text","text":"deep"}]]}}'
    New-NvJlOne 'a reply, content holds null and a string' '{"type":"assistant","message":{"content":[null,"x",{"type":"text","text":"ok"}]}}'
    New-NvJlOne 'a reply, message a string' '{"type":"assistant","message":"hello"}'
    New-NvJlOne 'a reply, message a list' '{"type":"assistant","message":[{"content":[{"type":"text","text":"a"}]},{"content":[{"type":"text","text":"b"}]}]}'
    New-NvJlOne 'a reply, thinking is not shown' '{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"hm","text":"secret"},{"type":"text","text":"shown"}]}}'
    New-NvJlOne 'a reply, synthetic' '{"type":"assistant","message":{"model":"<synthetic>","content":[{"type":"text","text":"Claude usage limit reached."}]}}'
    New-NvJlOne 'a tool, a command' '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls -la"}}]}}'
    New-NvJlOne 'a tool, a path' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"C:\\a\\b.txt"}}]}}'
    New-NvJlOne 'a tool, a pattern' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Grep","input":{"pattern":"foo.*bar"}}]}}'
    New-NvJlOne 'a tool, command wins over path and pattern' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"X","input":{"pattern":"p","file_path":"f","command":"c"}}]}}'
    New-NvJlOne 'a tool, path wins over pattern' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"X","input":{"pattern":"p","file_path":"f"}}]}}'
    New-NvJlOne 'a tool, an empty command falls to the path' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"X","input":{"command":"","file_path":"f"}}]}}'
    New-NvJlOne 'a tool, no input' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Task"}]}}'
    New-NvJlOne 'a tool, an input of nothing known' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Edit","input":{"old_string":"a"}}]}}'
    New-NvJlOne 'a tool, input a string' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Edit","input":"abc"}]}}'
    New-NvJlOne 'a tool, no name' '{"type":"assistant","message":{"content":[{"type":"tool_use","input":{"command":"c"}}]}}'
    New-NvJlOne 'a tool, a name that is a list' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":["a","b"],"input":{"command":"c"}}]}}'
    New-NvJlOne 'a tool, only the first line of a command' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"echo 1\necho 2\necho 3"}}]}}'
    New-NvJlOne 'a tool, a command of CRLF lines' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"echo 1\r\necho 2"}}]}}'
    New-NvJlOne 'a tool, a command that begins with a new line' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"\nls"}}]}}'
    New-NvJlOne 'a tool, a command that is a number' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":123}}]}}'
    New-NvJlOne 'a tool, a command that is a list' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":["a\nb","c"]}}]}}'
    New-NvJlOne 'a tool, a command that is an object' '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":{"a":1}}}]}}'
    New-NvJlOne 'a tool, Hangul and an astral' ('{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"echo ' + $hangul + ' ' + $smile + '"}}]}}')
    New-NvJlOne 'a reply then a tool then a reply' '{"type":"assistant","message":{"content":[{"type":"text","text":"a"},{"type":"tool_use","name":"Bash","input":{"command":"c"}},{"type":"text","text":"b"}]}}'

    # --- Claude: result ----------------------------------------------------------
    New-NvJlOne 'a result' '{"type":"result","subtype":"success","num_turns":3,"duration_ms":3723000}'
    New-NvJlOne 'a result, under a second' '{"type":"result","subtype":"success","num_turns":1,"duration_ms":999}'
    New-NvJlOne 'a result, no time' '{"type":"result","subtype":"success","num_turns":2}'
    New-NvJlOne 'a result, time 0' '{"type":"result","subtype":"success","num_turns":2,"duration_ms":0}'
    New-NvJlOne 'a result, time null' '{"type":"result","subtype":"success","num_turns":2,"duration_ms":null}'
    New-NvJlOne 'a result, time false' '{"type":"result","subtype":"success","num_turns":2,"duration_ms":false}'
    New-NvJlOne 'a result, no turns, no subtype' '{"type":"result","duration_ms":1500}'
    New-NvJlOne 'a result, an error' '{"type":"result","subtype":"error_max_turns","num_turns":25,"duration_ms":61000,"is_error":true}'
    New-NvJlOne 'a result, a day and an hour' '{"type":"result","subtype":"success","num_turns":9,"duration_ms":90061000}'
    New-NvJlOne 'a result, hours past a day' '{"type":"result","subtype":"success","num_turns":9,"duration_ms":172799999}'
    New-NvJlOne 'a result, a year' '{"type":"result","subtype":"success","num_turns":9,"duration_ms":31622400000}'
    New-NvJlOne 'a result, a part of a ms under half' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":999.4}'
    New-NvJlOne 'a result, a part of a ms over half' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":999.6}'
    New-NvJlOne 'a result, half a ms' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":59999.5}'
    New-NvJlOne 'a result, a fraction over a second' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":1999.9}'
    New-NvJlOne 'a result, a fraction' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":1500.5}'
    New-NvJlOne 'a result, a decimal with a zero' '{"type":"result","subtype":"s","num_turns":1.0,"duration_ms":2000.00}'
    New-NvJlOne 'a result, in an exponent' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":1e4}'
    New-NvJlOne 'a result, negative' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":-1500}'
    New-NvJlOne 'a result, negative under a second' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":-999.6}'
    New-NvJlOne 'a result, time a string of digits' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":"1500"}'
    New-NvJlOne 'a result, time a string with a fraction' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":"1500.7"}'
    New-NvJlOne 'a result, time a string with spaces' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":" 1500 "}'
    New-NvJlOne 'a result, time a string, 0' '{"type":"result","subtype":"s","num_turns":1,"duration_ms":"0"}'
    New-NvJlOne 'a result, turns a string and a list' '{"type":"result","subtype":["a","b"],"num_turns":"7","duration_ms":1000}'
    New-NvJlOne 'a result, two results in a row' '{"type":"result","subtype":"success","num_turns":1,"duration_ms":2000}'
    New-NvJlCase 'results one after another' @(
        (New-NvJlLine '{"type":"result","subtype":"a","num_turns":1,"duration_ms":1000}'),
        (New-NvJlLine '{"type":"result","subtype":"b","num_turns":1,"duration_ms":4000}'),
        (New-NvJlLine '{"type":"result","subtype":"c","num_turns":1}'),
        (New-NvJlLine '{"type":"result","subtype":"d","num_turns":1,"duration_ms":0}'))
    New-NvJlOne 'a top-level list of one result' '[{"type":"result","subtype":"a","num_turns":1,"duration_ms":2000}]'

    # --- Codex -------------------------------------------------------------------
    New-NvJlOne 'codex, a message' '{"type":"item.completed","item":{"id":"i1","type":"agent_message","text":"All done."}}'
    New-NvJlOne 'codex, a message with no text' '{"type":"item.completed","item":{"type":"agent_message"}}'
    New-NvJlOne 'codex, a message of empty text' '{"type":"item.completed","item":{"type":"agent_message","text":""}}'
    New-NvJlOne 'codex, a message of a list' '{"type":"item.completed","item":{"type":"agent_message","text":["a","b"]}}'
    New-NvJlOne 'codex, a message of a number' '{"type":"item.completed","item":{"type":"agent_message","text":5}}'
    New-NvJlOne 'codex, a command' '{"type":"item.completed","item":{"type":"command_execution","command":"powershell -c ls","exit_code":0}}'
    New-NvJlOne 'codex, a command of several lines' '{"type":"item.completed","item":{"type":"command_execution","command":"a\nb"}}'
    New-NvJlOne 'codex, a command that is null' '{"type":"item.completed","item":{"type":"command_execution","command":null}}'
    New-NvJlOne 'codex, a command that is missing' '{"type":"item.completed","item":{"type":"command_execution"}}'
    New-NvJlOne 'codex, another item' '{"type":"item.completed","item":{"type":"reasoning","text":"thinking"}}'
    New-NvJlOne 'codex, item types in capitals' '{"type":"ITEM.COMPLETED","item":{"type":"AGENT_MESSAGE","text":"x"}}'
    New-NvJlOne 'codex, no item' '{"type":"item.completed"}'
    New-NvJlOne 'codex, an item that is a string' '{"type":"item.completed","item":"agent_message"}'
    New-NvJlOne 'codex, an item started' '{"type":"item.started","item":{"type":"command_execution","command":"ls"}}'
    New-NvJlOne 'codex, a failed turn' '{"type":"turn.failed","error":{"message":"You exceeded your quota."}}'
    New-NvJlOne 'codex, a failed turn with no error' '{"type":"turn.failed"}'
    New-NvJlOne 'codex, a failed turn with an error that is a string' '{"type":"turn.failed","error":"flat"}'
    New-NvJlOne 'codex, an error' '{"type":"error","message":"stream closed"}'
    New-NvJlOne 'codex, an error with no message' '{"type":"error"}'
    New-NvJlOne 'codex, an error with a list for a message' '{"type":"error","message":["a","b"]}'
    New-NvJlOne 'codex, an error with a number for a message' '{"type":"error","message":503}'
    New-NvJlOne 'codex, thread and turn events say nothing' '{"type":"thread.started","thread_id":"t"}'
    New-NvJlOne 'codex, a turn completed says nothing' '{"type":"turn.completed","usage":{"input_tokens":1}}'
    New-NvJlOne 'an error in Hangul and an astral' ('{"type":"error","message":"' + $hangul + $smile + '"}')

    # --- Antigravity -------------------------------------------------------------
    # agy -p --output-format stream-json: a string `event` and its payload under the same name.
    # An agent_response's text arrives as fragments, one per ACTIVE line and the last in the DONE line.
    $agj = { param($i, $st, $ty, $x = '') '{"event":"step_update","step_update":{"conversation_id":"c1","step_index":' + $i + ',"state":"' + $st + '","step_type":"' + $ty + '"' + $x + '}}' }
    $agL = { param($i, $st, $ty, $x = '') New-NvJlLine (& $agj $i $st $ty $x) }
    $agText = { param($i, $st, $d) & $agL $i $st 'agent_response' ($(if ($null -ne $d) { ',"text_delta":' + $d })) }
    $agTool = { param($st, $name, $info) & $agL 5 $st 'tool' ($(if ($null -ne $name) { ',"tool_name":' + $name }) + $(if ($null -ne $info) { ',"tool_info":' + $info })) }
    New-NvJlOne 'agy, init' '{"event":"init","conversation_id":"c1","init":{"cwd":"C:\\work\\proj","tools":["run_command","view_file"]}}'
    New-NvJlOne 'agy, init with no conversation_id' '{"event":"init","init":{"cwd":"C:\\work\\proj"}}'
    New-NvJlOne 'agy, init with no cwd' '{"event":"init","conversation_id":"c1","init":{"tools":[]}}'
    New-NvJlOne 'agy, init with no init member' '{"event":"init","conversation_id":"c1"}'
    New-NvJlOne 'agy, init with an init that is null' '{"event":"init","conversation_id":"c1","init":null}'
    New-NvJlOne 'agy, init with an init that is a string' '{"event":"init","conversation_id":"c1","init":"C:\\work\\proj"}'
    New-NvJlOne 'agy, init with a cwd that is a number' '{"event":"init","conversation_id":"c1","init":{"cwd":5}}'
    New-NvJlOne 'agy, init with a conversation_id that is a list' '{"event":"init","conversation_id":["a","b"],"init":{"cwd":"x"}}'
    New-NvJlOne 'agy, init in Hangul and an astral' ('{"event":"init","conversation_id":"c1","init":{"cwd":"C:\\work\\' + $hangul + $smile + '"}}')
    New-NvJlOne 'agy, an event in capitals' '{"event":"INIT","conversation_id":"c1","init":{"cwd":"x"}}'
    New-NvJlOne 'agy, an event with a space' '{"event":"init ","conversation_id":"c1"}'
    New-NvJlOne 'agy, an event nobody knows' '{"event":"future_event","conversation_id":"c1"}'
    New-NvJlOne 'agy, an event that is a list of one' '{"event":["init"],"conversation_id":"c1","init":{"cwd":"x"}}'
    New-NvJlOne 'agy, an event that is a list of two' '{"event":["init","init"],"conversation_id":"c1"}'
    New-NvJlOne 'agy, an event that is true' '{"event":true,"conversation_id":"c1"}'
    New-NvJlOne 'agy, an event that is a number' '{"event":5,"conversation_id":"c1"}'
    New-NvJlOne 'agy, an event that is null' '{"event":null,"conversation_id":"c1"}'
    New-NvJlOne 'agy, an event that is an empty string' '{"event":"","conversation_id":"c1"}'
    New-NvJlOne 'agy, an event that is an object' '{"event":{"type":"init"},"conversation_id":"c1"}'
    New-NvJlOne 'agy, a name in capitals' '{"Event":"result","Result":{"Status":"SUCCESS","Num_Turns":2}}'
    New-NvJlOne 'agy, a Claude stream_event line is Claude''s' '{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"hi"}},"session_id":"s1"}'
    New-NvJlOne 'agy, a Claude line with an event object is still Claude''s' '{"type":"assistant","event":{"type":"init"},"message":{"content":[{"type":"text","text":"Claude''s reply"}]}}'
    New-NvJlOne 'agy, a line with a type and an event string is read by both' '{"type":"error","message":"m","event":"result","result":{"status":"SUCCESS","num_turns":1}}'
    New-NvJlOne 'agy, a Codex line carries no event' '{"type":"item.completed","item":{"type":"agent_message","text":"codex"}}'
    New-NvJlOne 'agy, a top-level list of one' '[{"event":"init","conversation_id":"c1","init":{"cwd":"x"}}]'
    New-NvJlOne 'agy, a top-level list of two' '[{"event":"init","conversation_id":"a"},{"event":"init","conversation_id":"b"}]'
    # agent_response: a step's whole text, when it is DONE
    New-NvJlCase 'agy, a step in fragments' @((& $agText 16 'ACTIVE' '"Wrote"'), (& $agText 16 'ACTIVE' '" `ok` to [probe2.txt](fi"'), (& $agText 16 'ACTIVE' '"le:///C:/work/proj/probe2.txt)"'), (& $agText 16 'DONE' '"\n"'))
    New-NvJlCase 'agy, a step still ACTIVE' @((& $agText 16 'ACTIVE' '"Wrote"'), (& $agText 16 'ACTIVE' '" it"'))
    New-NvJlCase 'agy, a DONE step with no text at all' @(& $agText 17 'DONE' $null)
    New-NvJlCase 'agy, a DONE step of an empty text' @(& $agText 17 'DONE' '""')
    New-NvJlCase 'agy, a DONE step of a text that is null' @(& $agText 17 'DONE' 'null')
    New-NvJlCase 'agy, a DONE step of a text that is zero' @(& $agText 17 'DONE' '0')
    New-NvJlCase 'agy, a DONE step of a text that is a number' @(& $agText 17 'DONE' '5')
    New-NvJlCase 'agy, a DONE step of a text that is a list' @(& $agText 17 'DONE' '["a","b"]')
    New-NvJlCase 'agy, a DONE step of a white space only' @(& $agText 17 'DONE' '"\n"')
    New-NvJlCase 'agy, a thinking step, then the reply' @((& $agText 17 'DONE' $null), (& $agText 18 'ACTIVE' '"Done"'), (& $agText 18 'DONE' '"."'))
    New-NvJlCase 'agy, two steps one after the other' @((& $agText 1 'ACTIVE' '"one "'), (& $agText 1 'DONE' '"a"'), (& $agText 2 'ACTIVE' '"two "'), (& $agText 2 'DONE' '"b"'))
    New-NvJlCase 'agy, steps taking turns' @((& $agText 1 'ACTIVE' '"a1 "'), (& $agText 2 'ACTIVE' '"b1 "'), (& $agText 1 'ACTIVE' '"a2"'), (& $agText 2 'DONE' '"b2"'), (& $agText 1 'DONE' '"!"'))
    New-NvJlCase 'agy, a step index used again after its DONE' @((& $agText 1 'ACTIVE' '"a"'), (& $agText 1 'DONE' '"b"'), (& $agText 1 'DONE' '"c"'))
    New-NvJlCase 'agy, a step in an ERROR state adds nothing' @((& $agText 1 'ACTIVE' '"one"'), (& $agText 1 'ERROR' '"x"'), (& $agText 1 'DONE' '"two"'))
    New-NvJlCase 'agy, a step with a state in lower case' @((& $agText 1 'active' '"low"'), (& $agText 1 'Done' '"er"'))
    New-NvJlCase 'agy, a step type in capitals' @(& $agL 1 'DONE' 'AGENT_RESPONSE' ',"text_delta":"loud"')
    New-NvJlCase 'agy, a step with no index, and one with the index as text' @((& $agL '"1"' 'ACTIVE' 'agent_response' ',"text_delta":"as "'), (& $agText 1 'DONE' '"text and number"'), (New-NvJlLine '{"event":"step_update","step_update":{"state":"ACTIVE","step_type":"agent_response","text_delta":"no "}}'), (New-NvJlLine '{"event":"step_update","step_update":{"state":"DONE","step_type":"agent_response","text_delta":"index"}}'))
    New-NvJlCase 'agy, fragments left by a cut run are forgotten at the next init' @((& $agText 3 'ACTIVE' '"lost "'), (New-NvJlLine '{"event":"init","conversation_id":"c2"}'), (& $agText 3 'DONE' '"found"'))
    New-NvJlCase 'agy, fragments that are text, a number, a list, zero and null' @((& $agText 1 'ACTIVE' '5'), (& $agText 1 'ACTIVE' '["a","b"]'), (& $agText 1 'ACTIVE' '0'), (& $agText 1 'ACTIVE' '""'), (& $agText 1 'ACTIVE' 'null'), (& $agText 1 'DONE' '"."'))
    New-NvJlCase 'agy, a step cut off, as a tail leaves it' @((& $agText 1 'DONE' '"end of a step"'), (& $agText 2 'ACTIVE' '"cut"'))
    New-NvJlCase 'agy, a reply in Hangul and an astral' @((& $agText 1 'ACTIVE' ('"' + $hangul + ' "')), (& $agText 1 'DONE' ('"' + $smile + '"')))
    New-NvJlOne 'agy, a step_update that is a string' '{"event":"step_update","step_update":"plain"}'
    New-NvJlOne 'agy, a step_update that is null' '{"event":"step_update","step_update":null}'
    New-NvJlOne 'agy, a step_update that is an empty list' '{"event":"step_update","step_update":[]}'
    New-NvJlOne 'agy, a step_update missing' '{"event":"step_update"}'
    New-NvJlOne 'agy, the prompt is no entry' (& $agj 0 'DONE' 'user_input' ',"text_delta":"build it"')
    New-NvJlOne 'agy, a system message is no entry' (& $agj 3 'DONE' 'system_message' ',"text_delta":"note"')
    New-NvJlOne 'agy, a step type nobody knows' (& $agj 3 'DONE' 'surprise' ',"text_delta":"x","tool_name":"t"')
    New-NvJlOne 'agy, a step with no type' '{"event":"step_update","step_update":{"state":"DONE","text_delta":"x"}}'
    # tool: one entry at DONE or ERROR
    New-NvJlCase 'agy, a tool ACTIVE' @(& $agTool 'ACTIVE' '"run_command"' '{"name":"run_command","parameters":{"CommandLine":"npm test"}}')
    New-NvJlCase 'agy, a tool, its command' @(& $agTool 'DONE' '"run_command"' '{"name":"run_command","parameters":{"CommandLine":"npm test"},"output":"ok"}')
    New-NvJlCase 'agy, a tool, its path' @(& $agTool 'DONE' '"view_file"' '{"name":"view_file","parameters":{"Path":"C:\\work\\proj\\a.txt"}}')
    New-NvJlCase 'agy, a tool with a command and a path takes the command' @(& $agTool 'DONE' '"x"' '{"parameters":{"Path":"p","CommandLine":"c"}}')
    New-NvJlCase 'agy, a tool with an empty command takes the path' @(& $agTool 'DONE' '"x"' '{"parameters":{"CommandLine":"","Path":"p"}}')
    New-NvJlCase 'agy, a tool with a command of several lines' @(& $agTool 'DONE' '"run_command"' '{"parameters":{"CommandLine":"a\nb\nc"}}')
    New-NvJlCase 'agy, a tool whose command begins with a newline' @(& $agTool 'DONE' '"run_command"' '{"parameters":{"CommandLine":"\nls"}}')
    New-NvJlCase 'agy, a tool with other parameters is its name alone' @(& $agTool 'DONE' '"grep_search"' '{"name":"grep_search","parameters":{"Query":"x","SearchPath":"y"}}')
    New-NvJlCase 'agy, a tool with no parameters' @(& $agTool 'DONE' '"x"' '{"name":"x"}')
    New-NvJlCase 'agy, a tool with parameters that are null' @(& $agTool 'DONE' '"x"' '{"parameters":null}')
    New-NvJlCase 'agy, a tool with parameters that are a string' @(& $agTool 'DONE' '"x"' '{"parameters":"CommandLine"}')
    New-NvJlCase 'agy, a tool with a command that is a number' @(& $agTool 'DONE' '"x"' '{"parameters":{"CommandLine":5}}')
    New-NvJlCase 'agy, a tool with a command that is a list' @(& $agTool 'DONE' '"x"' '{"parameters":{"CommandLine":["a","b"]}}')
    New-NvJlCase 'agy, a tool with no tool_info' @(& $agTool 'DONE' '"x"' $null)
    New-NvJlCase 'agy, a tool with a tool_info that is a string' @(& $agTool 'DONE' '"x"' '"info"')
    New-NvJlCase 'agy, a tool with a tool_info that is null' @(& $agTool 'DONE' '"x"' 'null')
    New-NvJlCase 'agy, a tool with no name' @(& $agTool 'DONE' $null '{"parameters":{"CommandLine":"ls"}}')
    New-NvJlCase 'agy, a tool with no name and no argument' @(& $agTool 'DONE' $null $null)
    New-NvJlCase 'agy, a tool with a name that is a number' @(& $agTool 'DONE' '5' '{"parameters":{"Path":"p"}}')
    New-NvJlCase 'agy, a tool that failed' @(& $agTool 'ERROR' '"view_file"' '{"name":"view_file","parameters":{"Path":"C:\\work\\proj\\gone.txt"},"error":{"type":"TOOL_ERROR","message":"file does not exist"}}')
    New-NvJlCase 'agy, a tool that failed, no error' @(& $agTool 'ERROR' '"view_file"' '{"parameters":{"Path":"p"}}')
    New-NvJlCase 'agy, a tool that failed, an error that is a string' @(& $agTool 'ERROR' '"view_file"' '{"parameters":{"Path":"p"},"error":"flat"}')
    New-NvJlCase 'agy, a tool that failed, an error with no message' @(& $agTool 'ERROR' '"view_file"' '{"parameters":{"Path":"p"},"error":{"type":"TOOL_ERROR"}}')
    New-NvJlCase 'agy, a tool that failed, a message that is a number' @(& $agTool 'ERROR' '"view_file"' '{"parameters":{"Path":"p"},"error":{"message":503}}')
    New-NvJlCase 'agy, a tool that failed, its state in lower case' @(& $agTool 'error' '"view_file"' '{"parameters":{"Path":"p"},"error":{"message":"gone"}}')
    New-NvJlCase 'agy, a tool that is DONE with an error member' @(& $agTool 'DONE' '"view_file"' '{"parameters":{"Path":"p"},"error":{"message":"gone"}}')
    New-NvJlCase 'agy, a tool in a state nobody knows' @(& $agTool 'FAILED' '"x"' '{"parameters":{"Path":"p"}}')
    New-NvJlCase 'agy, a tool with no state' @(New-NvJlLine '{"event":"step_update","step_update":{"step_index":5,"step_type":"tool","tool_name":"x"}}')
    # result: the run's end - an error, what agy refused, then the result with no time
    New-NvJlOne 'agy, a result' '{"event":"result","result":{"conversation_id":"c1","status":"SUCCESS","response":"Done.","duration_seconds":4.5,"num_turns":1,"usage":{"input_tokens":1}}}'
    New-NvJlOne 'agy, a result on a resumed chat shows no time' '{"event":"result","result":{"status":"SUCCESS","response":"Done.","duration_seconds":48618.77,"num_turns":7}}'
    New-NvJlOne 'agy, a result with an error' '{"event":"result","result":{"status":"ERROR","response":"","error":"conversation \"c1\" not found","finished_reason":"error","duration_seconds":0.3,"num_turns":0}}'
    New-NvJlOne 'agy, a result with an error that is empty' '{"event":"result","result":{"status":"ERROR","error":"","num_turns":0}}'
    New-NvJlOne 'agy, a result with an error that is a number' '{"event":"result","result":{"status":"ERROR","error":5,"num_turns":0}}'
    New-NvJlOne 'agy, a result with an error that is a list' '{"event":"result","result":{"status":"ERROR","error":["a","b"],"num_turns":0}}'
    New-NvJlOne 'agy, a result with an error that is an object' '{"event":"result","result":{"status":"ERROR","error":{"k":1},"num_turns":0}}'
    New-NvJlOne 'agy, a result that timed out' '{"event":"result","result":{"status":"ERROR","response":"","finished_reason":"print_timeout","duration_seconds":60.0,"num_turns":1}}'
    New-NvJlOne 'agy, a timeout in capitals' '{"event":"result","result":{"status":"ERROR","finished_reason":"PRINT_TIMEOUT","num_turns":1}}'
    New-NvJlOne 'agy, a timeout with an error says only that it timed out' '{"event":"result","result":{"status":"ERROR","error":"deadline exceeded","finished_reason":"print_timeout","num_turns":1}}'
    New-NvJlOne 'agy, another finished_reason' '{"event":"result","result":{"status":"SUCCESS","finished_reason":"stop","num_turns":1}}'
    New-NvJlOne 'agy, a result of what agy refused' '{"event":"result","result":{"status":"SUCCESS","response":"","num_turns":7,"denied_actions":[{"action":"write_file","display_name":"Edit"}]}}'
    New-NvJlOne 'agy, a result of two refusals' '{"event":"result","result":{"status":"SUCCESS","num_turns":2,"denied_actions":[{"action":"write_file","display_name":"Edit"},{"action":"run_command","display_name":"Run command"}]}}'
    New-NvJlOne 'agy, a refusal that is one object' '{"event":"result","result":{"status":"SUCCESS","num_turns":2,"denied_actions":{"action":"write_file","display_name":"Edit"}}}'
    New-NvJlOne 'agy, a refusal with no display_name names its action' '{"event":"result","result":{"status":"SUCCESS","num_turns":2,"denied_actions":[{"action":"write_file"},{"action":"run_command","display_name":""}]}}'
    New-NvJlOne 'agy, a refusal with neither is no name' '{"event":"result","result":{"status":"SUCCESS","num_turns":2,"denied_actions":[{"x":1},{"action":"","display_name":""},null,{"action":"a"}]}}'
    New-NvJlOne 'agy, the same refusal twice is named once' '{"event":"result","result":{"status":"SUCCESS","num_turns":2,"denied_actions":[{"display_name":"Edit"},{"display_name":"Edit"},{"display_name":"edit"}]}}'
    New-NvJlOne 'agy, four refusals name the first three' '{"event":"result","result":{"status":"SUCCESS","num_turns":2,"denied_actions":[{"display_name":"a"},{"display_name":"b"},{"display_name":"c"},{"display_name":"d"}]}}'
    New-NvJlOne 'agy, three refusals of one name and a fourth' '{"event":"result","result":{"status":"SUCCESS","num_turns":2,"denied_actions":[{"display_name":"a"},{"display_name":"a"},{"display_name":"a"},{"display_name":"b"}]}}'
    New-NvJlOne 'agy, refusals that are strings' '{"event":"result","result":{"status":"SUCCESS","num_turns":2,"denied_actions":["write_file","run_command"]}}'
    New-NvJlOne 'agy, refusals that are null' '{"event":"result","result":{"status":"SUCCESS","num_turns":2,"denied_actions":null}}'
    New-NvJlOne 'agy, refusals that are an empty list' '{"event":"result","result":{"status":"SUCCESS","num_turns":2,"denied_actions":[]}}'
    New-NvJlOne 'agy, a refusal and an error' '{"event":"result","result":{"status":"ERROR","error":"boom","num_turns":1,"denied_actions":[{"display_name":"Edit"}]}}'
    New-NvJlOne 'agy, a refusal and a timeout' '{"event":"result","result":{"status":"ERROR","finished_reason":"print_timeout","num_turns":1,"denied_actions":[{"display_name":"Edit"}]}}'
    New-NvJlOne 'agy, a result with no status and no turns' '{"event":"result","result":{"response":"x"}}'
    New-NvJlOne 'agy, a result with a status that is a list' '{"event":"result","result":{"status":["a","b"],"num_turns":[1,2]}}'
    New-NvJlOne 'agy, a result that is null' '{"event":"result","result":null}'
    New-NvJlOne 'agy, a result that is a string' '{"event":"result","result":"plain"}'
    New-NvJlOne 'agy, a result that is an empty list' '{"event":"result","result":[]}'
    New-NvJlOne 'agy, a result missing' '{"event":"result"}'
    # a whole run, as agy 1.6.0 wrote one on a resumed chat
    New-NvJlCase 'agy, a run line by line' @((New-NvJlLine '{"event":"init","conversation_id":"c1","init":{"cwd":"C:\\work\\proj","tools":["run_command","write_to_file"]}}'),
        (& $agL 16 'DONE' 'user_input'), (& $agText 17 'DONE' $null),
        (& $agTool 'ACTIVE' '"run_command"' '{"name":"run_command","parameters":{"CommandLine":"Get-ChildItem C:\\work\\proj"}}'),
        (& $agTool 'DONE' '"run_command"' '{"name":"run_command","parameters":{"CommandLine":"Get-ChildItem C:\\work\\proj"},"output":"a.txt"}'),
        (& $agText 19 'ACTIVE' '"Wrote"'), (& $agText 19 'ACTIVE' '" `ok` to [probe2.txt](fi"'), (& $agText 19 'DONE' '"\n"'),
        (New-NvJlLine '{"event":"result","result":{"conversation_id":"c1","status":"SUCCESS","response":"Wrote `ok` to [probe2.txt](fi\n","duration_seconds":45209.5,"num_turns":3}}'))
    New-NvJlCase 'agy, a run that was refused' @((New-NvJlLine '{"event":"init","conversation_id":"c1","init":{"cwd":"C:\\work\\proj"}}'), (& $agL 16 'DONE' 'user_input'), (& $agText 17 'DONE' $null),
        (& $agTool 'ACTIVE' '"write_file"' '{"name":"write_file","parameters":{"Path":"C:\\work\\proj\\probe4.txt"}}'),
        (& $agTool 'ERROR' '"write_file"' '{"name":"write_file","parameters":{"Path":"C:\\work\\proj\\probe4.txt"},"error":{"type":"TOOL_ERROR","message":"permission check failed for write_file"}}'),
        (New-NvJlLine '{"event":"result","result":{"conversation_id":"c1","status":"SUCCESS","response":"","num_turns":7,"denied_actions":[{"action":"write_file","display_name":"Edit"}]}}'))
    New-NvJlCase 'agy, two runs in one log, a retry' @((New-NvJlLine '{"event":"init","conversation_id":"c1","init":{"cwd":"x"}}'), (& $agText 1 'ACTIVE' '"cut "'),
        (New-NvJlLine '{"event":"init","conversation_id":"c1","init":{"cwd":"x"}}'), (& $agText 1 'DONE' '"whole"'), (New-NvJlLine '{"event":"result","result":{"status":"SUCCESS","num_turns":1}}'))
    New-NvJlCase 'agy, a log of Claude, agy and Codex lines' @((New-NvJlLine '{"type":"system","subtype":"init","session_id":"s","model":"m","permissionMode":"auto","claude_code_version":"1"}'),
        (New-NvJlLine '{"event":"init","conversation_id":"c1","init":{"cwd":"x"}}'), (& $agText 1 'DONE' '"agy"'), (New-NvJlLine '{"type":"item.completed","item":{"type":"agent_message","text":"codex"}}'))
    New-NvJlCase 'agy, a run in CRLF' @((New-NvJlLine '{"event":"init","conversation_id":"c1","init":{"cwd":"x"}}' "`r`n"), (New-NvJlLine (& $agj 1 'ACTIVE' 'agent_response' ',"text_delta":"a"') "`r`n"),
        (New-NvJlLine (& $agj 1 'DONE' 'agent_response' ',"text_delta":"b"') "`r`n"), (New-NvJlLine '{"event":"result","result":{"status":"SUCCESS","num_turns":1}}' "`r`n"))
    New-NvJlCase 'agy, a run after a mark' @((New-NvJlHexPart 'EFBBBF'), (New-NvJlLine '{"event":"init","conversation_id":"c1","init":{"cwd":"x"}}'), (& $agText 1 'DONE' '"a"'))
    $agRun = @((New-NvJlLine '{"event":"init","conversation_id":"c1","init":{"cwd":"x"}}'), (& $agText 1 'ACTIVE' '"first "'), (& $agText 1 'DONE' '"step"'),
        (& $agText 2 'ACTIVE' '"second "'), (& $agText 2 'ACTIVE' '"step "'), (& $agText 2 'DONE' '"."'), (New-NvJlLine '{"event":"result","result":{"status":"SUCCESS","num_turns":1}}'))
    $agLen = (& $agj 2 'ACTIVE' 'agent_response' ',"text_delta":"second "').Length + 1
    New-NvJlCase 'agy, a tail cut in a run drops its first line' $agRun -Max 380
    New-NvJlCase 'agy, a tail that begins in the middle of a step' $agRun -Max (3 * $agLen + 60)
    New-NvJlCase 'agy, a tail of the last line of a run' $agRun -Max 70
    $p = @(New-NvJlPart '{"event":"step_update","step_update":{"step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"') + @(New-NvJlFill 1048576) + @(New-NvJlPart ('"}}' + "`n")) + @(New-NvJlLine '{"event":"result","result":{"status":"SUCCESS","num_turns":1}}')
    New-NvJlCase 'agy, a step line over 1 MB is passed over' $p
    $p = @((& $agText 1 'ACTIVE' '"a"')) + @(New-NvJlPart '{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"') + @(New-NvJlFill 1048576) + @(New-NvJlPart ('"}}' + "`n")) + @(& $agText 1 'DONE' '"b"')
    New-NvJlCase 'agy, a fragment line over 1 MB is missing from its step' $p
    $p = @(New-NvJlPart '{"event":"step_update","step_update":{"step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"') + @(New-NvJlFill 100000) + @(New-NvJlPart ('"}}' + "`n")) + @(New-NvJlLine '{"event":"result","result":{"status":"SUCCESS","num_turns":1}}')
    New-NvJlCase 'agy, a reply over several 40 KB pieces' $p

    # --- type, and what is no entry ----------------------------------------------
    New-NvJlOne 'a user line is passed over' '{"type":"user","message":{"content":"the prompt"}}'
    New-NvJlOne 'a user line in capitals is passed over' '{"TYPE":"USER","message":{"content":"x"}}'
    New-NvJlOne 'a user line, its type in capitals' '{"type":"User","message":"x"}'
    New-NvJlOne 'a user line of exactly its prefix' '{"type":"user"'
    New-NvJlOne 'a user line, a space after the brace is not the prefix' '{ "type":"user","message":"x"}'
    New-NvJlOne 'a user line, a space in it is not the prefix' '{"type": "user","message":"x"}'
    New-NvJlOne 'a user line, the name second is not the prefix' '{"a":1,"type":"user"}'
    New-NvJlOne 'a user line of two types, user then error' '{"type":"user","type2":"x"}'
    New-NvJlOne 'a line like the prefix but longer' '{"type":"users","message":"x"}'
    New-NvJlOne 'a line a character short of the prefix' '{"type":"user"}'
    New-NvJlOne 'a user line of 13 bytes' '{"type":"user'
    New-NvJlOne 'a rate limit event' '{"type":"rate_limit_event","rate_limit_info":{"status":"rejected"}}'
    New-NvJlOne 'a type nobody knows' '{"type":"mystery","message":"x"}'
    New-NvJlOne 'no type' '{"message":"x","subtype":"init"}'
    New-NvJlOne 'a type that is null' '{"type":null,"message":"x"}'
    New-NvJlOne 'a type that is a number' '{"type":5,"message":"x"}'
    New-NvJlOne 'a type that is true' '{"type":true,"message":"x"}'
    New-NvJlOne 'a type that is an empty list' '{"type":[],"message":"x"}'
    New-NvJlOne 'a type that is a list of two' '{"type":["error","error"],"message":"twice"}'
    New-NvJlOne 'a type that is a list of two kinds' '{"type":["error","turn.failed"],"message":"m","error":{"message":"e"}}'
    New-NvJlOne 'a type that is an object' '{"type":{"a":1},"message":"x"}'
    New-NvJlOne 'a type in capitals' '{"type":"ERROR","message":"loud"}'
    New-NvJlOne 'a type with a space' '{"type":"error ","message":"x"}'
    New-NvJlOne 'a name in capitals' '{"Type":"error","Message":"cased"}'
    New-NvJlOne 'a name given twice keeps the last' '{"type":"error","message":"first","message":"second"}'
    New-NvJlOne 'names that differ by case are refused' '{"type":"error","Type":"error","message":"x"}'
    New-NvJlOne 'a type that is a soft hyphen away' ('{"type":"err' + [char]0xAD + 'or","message":"x"}')

    # --- what the JSON may be ----------------------------------------------------
    New-NvJlOne 'a top-level list of two' '[{"type":"error","message":"a"},{"type":"error","message":"b"}]'
    New-NvJlOne 'a top-level list of one' '[{"type":"error","message":"a"}]'
    New-NvJlOne 'a top-level empty list' '[]'
    New-NvJlOne 'a top-level list in a list' '[[{"type":"error","message":"a"}]]'
    New-NvJlOne 'a top-level list of mixed' '[{"type":"error","message":"a"},{"type":"system","subtype":"init","model":"m"},5,"x"]'
    New-NvJlOne 'a top-level list of text blocks' '[{"type":"assistant","message":{"content":[{"type":"text","text":"a"}]}},{"type":"assistant","message":{"content":[{"type":"text","text":"b"}]}}]'
    New-NvJlOne 'a top-level string' '"error"'
    New-NvJlOne 'a top-level number' '5'
    New-NvJlOne 'a top-level null' 'null'
    New-NvJlOne 'a top-level true' 'true'
    New-NvJlOne 'an empty object' '{}'
    New-NvJlOne 'a deeper object than it reads' ('{"type":"error","message":"deep","x":' + ('[' * 120) + (']' * 120) + '}')
    New-NvJlOne 'a deep object it reads' ('{"type":"error","message":"deep","x":' + ('[' * 30) + (']' * 30) + '}')
    New-NvJlOne 'single quotes' "{'type':'error','message':'quoted'}"
    New-NvJlOne 'a trailing comma' '{"type":"error","message":"comma",}'
    New-NvJlOne 'a comment' '{"type":"error","message":"c"} // note'
    New-NvJlOne 'a comment inside' '{"type":"error", /* hm */ "message":"c"}'
    New-NvJlOne 'bare names' '{type:"error",message:"bare"}'
    New-NvJlOne 'NaN in a field' '{"type":"error","message":"nan","x":NaN}'
    New-NvJlOne 'a date in a field' '{"type":"error","message":"date","at":"2026-01-01T10:00:00Z"}'
    New-NvJlOne 'a .NET date in a field' '{"type":"error","message":"date","at":"\/Date(1700000000000)\/"}'
    New-NvJlOne 'a big number in a field' '{"type":"error","message":"big","n":123456789012345678901234567890}'
    New-NvJlOne 'a name that PowerShell refuses' '{"type":"error","message":"x","":1}'
    New-NvJlOne 'a name of PSObject' '{"type":"error","message":"x","psobject":1}'

    # --- damaged lines -----------------------------------------------------------
    New-NvJlOne 'not JSON' 'this is not json'
    New-NvJlOne 'a cut line' '{"type":"error","message":"cut'
    New-NvJlOne 'JSON then more' '{"type":"error","message":"a"} {"type":"error","message":"b"}'
    New-NvJlOne 'JSON then garbage' '{"type":"error","message":"a"} xyz'
    New-NvJlOne 'a line of spaces' '   '
    New-NvJlOne 'a line of tabs' "`t`t"
    New-NvJlOne 'a line of a lone carriage return' '' "`r`n"
    New-NvJlOne 'a line of two carriage returns' "`r" "`r`n"
    New-NvJlCase 'a bad line between two good ones' @((New-NvJlErr 'a'), (New-NvJlLine 'garbage'), (New-NvJlErr 'b'))
    New-NvJlCase 'many bad lines and one good' @((New-NvJlLine '{'), (New-NvJlLine '}'), (New-NvJlLine '""'), (New-NvJlErr 'ok'), (New-NvJlLine '[1,'))
    New-NvJlCase 'a last line with no newline' @((New-NvJlErr 'a'), (New-NvJlLine '{"type":"error","message":"b"}' ''))
    New-NvJlCase 'a last line cut mid-JSON, no newline' @((New-NvJlErr 'a'), (New-NvJlLine '{"type":"error","mess' ''))
    New-NvJlCase 'a file that is one line with no newline' @(New-NvJlLine '{"type":"error","message":"solo"}' '')
    New-NvJlCase 'blank lines between entries' @((New-NvJlErr 'a'), (New-NvJlPart "`n`n"), (New-NvJlErr 'b'), (New-NvJlPart "`r`n"), (New-NvJlErr 'c'))
    New-NvJlCase 'a NUL in a line' @((New-NvJlErr 'a'), (New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A226100227D0A'), (New-NvJlErr 'b'))
    New-NvJlCase 'a NUL line' @((New-NvJlHexPart '000000'), (New-NvJlPart "`n"), (New-NvJlErr 'b'))

    # --- line ends ---------------------------------------------------------------
    New-NvJlCase 'every line in CRLF' @((New-NvJlErr 'a' "`r`n"), (New-NvJlErr 'b' "`r`n"), (New-NvJlErr 'c' "`r`n"))
    New-NvJlCase 'CRLF and LF mixed' @((New-NvJlErr 'a' "`r`n"), (New-NvJlErr 'b' "`n"), (New-NvJlErr 'c' "`r`n"))
    New-NvJlCase 'a last line in CRLF with no LF' @((New-NvJlErr 'a'), (New-NvJlErr 'b' "`r"))
    New-NvJlCase 'a line ending in two carriage returns' @((New-NvJlErr 'a' "`r`r`n"), (New-NvJlErr 'b'))
    New-NvJlCase 'a carriage return alone ends no line' @((New-NvJlErr 'a' "`r"), (New-NvJlErr 'b'))
    New-NvJlCase 'a user line in CRLF' @((New-NvJlLine '{"type":"user","message":"x"}' "`r`n"), (New-NvJlErr 'b' "`r`n"))
    New-NvJlCase 'a result in CRLF' @(New-NvJlLine '{"type":"result","subtype":"s","num_turns":1,"duration_ms":1000}' "`r`n")
    New-NvJlCase 'a carriage return inside a string' @(New-NvJlLine ('{"type":"error","message":"a' + "`r" + 'b"}'))
    New-NvJlCase 'a vertical tab and a form feed around' @(New-NvJlLine ([string][char]0x0B + '{"type":"error","message":"v"}' + [char]0x0C))
    New-NvJlCase 'a line separator (U+2028) is no line end' @(New-NvJlLine ('{"type":"error","message":"a' + [char]0x2028 + 'b"}'))
    New-NvJlCase 'a next line (U+0085) is no line end' @(New-NvJlLine ('{"type":"error","message":"a' + [char]0x85 + 'b"}'))

    # --- bytes -------------------------------------------------------------------
    New-NvJlCase 'a mark at the start' @((New-NvJlHexPart 'EFBBBF'), (New-NvJlErr 'a'), (New-NvJlErr 'b'))
    New-NvJlCase 'a mark at the start of a user line' @((New-NvJlHexPart 'EFBBBF'), (New-NvJlLine '{"type":"user","message":"x"}'), (New-NvJlErr 'b'))
    New-NvJlCase 'a mark, then a line of CRLF' @((New-NvJlHexPart 'EFBBBF'), (New-NvJlErr 'a' "`r`n"))
    New-NvJlCase 'a mark twice' @((New-NvJlHexPart 'EFBBBFEFBBBF'), (New-NvJlErr 'a'))
    New-NvJlCase 'a mark on the second line' @((New-NvJlErr 'a'), (New-NvJlHexPart 'EFBBBF'), (New-NvJlErr 'b'))
    New-NvJlCase 'a mark and a blank first line' @((New-NvJlHexPart 'EFBBBF0A'), (New-NvJlErr 'b'))
    New-NvJlCase 'a mark cut short' @((New-NvJlHexPart 'EFBB'), (New-NvJlErr 'a'))
    New-NvJlCase 'a UTF-16 file with its mark' @(New-NvJlHexPart (ConvertTo-NvHex ([System.Text.Encoding]::Unicode.GetPreamble() + [System.Text.Encoding]::Unicode.GetBytes('{"type":"error","message":"u16"}' + "`r`n"))))
    New-NvJlCase 'a UTF-16 file without a mark' @(New-NvJlHexPart (ConvertTo-NvHex ([System.Text.Encoding]::Unicode.GetBytes('{"type":"error","message":"u16"}' + "`n"))))
    New-NvJlCase 'a byte that is no UTF-8 in a reply' @((New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A2261FF62227D0A'), (New-NvJlErr 'b'))
    New-NvJlCase 'two bytes that are no UTF-8' @(New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A22FFFE227D0A')
    New-NvJlCase 'a lone continuation byte' @(New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A22618062227D0A')
    New-NvJlCase 'an overlong lead and a continuation' @(New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A22E08062227D0A')
    New-NvJlCase 'a surrogate half in UTF-8' @(New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A22EDA0BD62227D0A')
    New-NvJlCase 'a four byte lead past U+10FFFF' @(New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A22F4908080227D0A')
    New-NvJlCase 'a lead and a break in the middle of a sequence' @(New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A22E282227D0A')
    New-NvJlCase 'a line cut in the middle of a character' @((New-NvJlErr 'a'), (New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A22E2'), (New-NvJlPart "`n"), (New-NvJlErr 'b'))
    New-NvJlCase 'a line cut in the middle of a four byte character, no newline' @(New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A22F09F98')
    New-NvJlCase 'a line that ends in a lead byte before the quote' @(New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A22C3227D0A')
    New-NvJlCase 'a string that ends in a lead byte, a cut JSON' @(New-NvJlHexPart '7B2274797065223A226572726F72222C226D657373616765223A22E282')
    New-NvJlCase 'a NUL and a bad byte in a user line' @((New-NvJlHexPart '7B2274797065223A2275736572222C2278223A22FF00227D0A'), (New-NvJlErr 'b'))
    New-NvJlCase 'a bad byte in the prefix of a user line' @((New-NvJlHexPart '7B2274797065223AFF75736572227D0A'), (New-NvJlErr 'b'))
    New-NvJlCase 'a bad byte inside a name, a type' @((New-NvJlHexPart '7B2274797065223A226572FF6F72222C226D657373616765223A2278227D0A'), (New-NvJlErr 'b'))
    New-NvJlCase 'a soft hyphen in the user prefix' @((New-NvJlHexPart '7B2274797065223A22757365C2AD72227D0A'), (New-NvJlErr 'b'))
    New-NvJlCase 'Hangul and an astral, a mark and CRLF' @((New-NvJlHexPart 'EFBBBF'), (New-NvJlLine ('{"type":"assistant","message":{"content":[{"type":"text","text":"' + $hangul + ' ' + $smile + '"}]}}') "`r`n"))
    New-NvJlCase 'an escaped slash and a Hangul name' @(New-NvJlLine ('{"type":"error","message":"a\/b","' + $hangul + '":1}'))

    # --- the tail: -MaxBytes -----------------------------------------------------
    # three lines of $n bytes with their newline, 3 * $n in all
    $n = ('{"type":"error","message":"aaaa"}').Length + 1
    $e3 = @((New-NvJlErr 'aaaa'), (New-NvJlErr 'bbbb'), (New-NvJlErr 'cccc'))
    New-NvJlCase 'max: the whole file when it fits' $e3 -Max (3 * $n)
    New-NvJlCase 'max: more than the file' $e3 -Max 4096
    New-NvJlCase 'max: none' $e3 -Max 0
    New-NvJlCase 'max: a byte short, the first line is cut' $e3 -Max (3 * $n - 1)
    New-NvJlCase 'max: the tail begins in the first line' $e3 -Max (3 * $n - 5)
    New-NvJlCase 'max: the tail begins on the second line, which is dropped' $e3 -Max (2 * $n)
    New-NvJlCase 'max: the tail begins a byte into the second line' $e3 -Max (2 * $n - 1)
    New-NvJlCase 'max: the tail begins on the last line, which is dropped' $e3 -Max $n
    New-NvJlCase 'max: the tail is the last line less its first byte' $e3 -Max ($n - 1)
    New-NvJlCase 'max: the tail is a part of the last line' $e3 -Max 20
    New-NvJlCase 'max: one byte' $e3 -Max 1
    New-NvJlCase 'max: a tail across a user line' @((New-NvJlErr 'aaaa'), (New-NvJlLine '{"type":"user","message":"x"}'), (New-NvJlErr 'cccc'), (New-NvJlErr 'dddd')) -Max (2 * $n + 20)
    New-NvJlCase 'max: a tail of no newline at all' @(New-NvJlLine ('{"type":"error","message":"' + ('z' * 200) + '"}')) -Max 50
    New-NvJlCase 'max: a file of one line, no newline, the tail whole' @(New-NvJlLine '{"type":"error","message":"solo"}' '') -Max 100
    New-NvJlCase 'max: a file of one line, a byte short' @(New-NvJlLine '{"type":"error","message":"solo"}' '') -Max 32
    New-NvJlCase 'max: a file of one line, as long as max' @(New-NvJlLine '{"type":"error","message":"solo"}' '') -Max 33
    New-NvJlCase 'max: a mark, the file is as long as max' @((New-NvJlHexPart 'EFBBBF'), (New-NvJlErr 'aaaa'), (New-NvJlErr 'bbbb')) -Max (3 + 2 * $n)
    New-NvJlCase 'max: a mark, a byte more than the file' @((New-NvJlHexPart 'EFBBBF'), (New-NvJlErr 'aaaa'), (New-NvJlErr 'bbbb')) -Max (3 + 2 * $n + 1)
    New-NvJlCase 'max: a mark, the tail a byte short of the file' @((New-NvJlHexPart 'EFBBBF'), (New-NvJlErr 'aaaa'), (New-NvJlErr 'bbbb')) -Max (3 + 2 * $n - 1)
    New-NvJlCase 'max: a mark, the tail is the second line' @((New-NvJlHexPart 'EFBBBF'), (New-NvJlErr 'aaaa'), (New-NvJlErr 'bbbb'), (New-NvJlErr 'cccc')) -Max (2 * $n)
    New-NvJlCase 'max: the tail begins in the middle of a Hangul character' @((New-NvJlErr 'aaaa'), (New-NvJlLine ('{"type":"error","message":"' + $hangul + $hangul + '"}')), (New-NvJlErr 'cccc')) -Max ($n + 20)
    New-NvJlCase 'max: CRLF, the tail begins on a line' @((New-NvJlErr 'aaaa' "`r`n"), (New-NvJlErr 'bbbb' "`r`n"), (New-NvJlErr 'cccc' "`r`n")) -Max (2 * ($n + 1))
    New-NvJlCase 'max: CRLF, the tail begins at the LF' @((New-NvJlErr 'aaaa' "`r`n"), (New-NvJlErr 'bbbb' "`r`n"), (New-NvJlErr 'cccc' "`r`n")) -Max (2 * ($n + 1) + 1)
    New-NvJlCase 'max: the tail has a reply and a result' @((New-NvJlErr 'aaaa'), (New-NvJlLine '{"type":"assistant","message":{"content":[{"type":"text","text":"Reply."}]}}'), (New-NvJlLine '{"type":"result","subtype":"success","num_turns":1,"duration_ms":1000}')) -Max 150

    # --- the 40 KB pieces --------------------------------------------------------
    # a user's line to just short of 40 KB (40960 bytes), then lines across it
    $p = @(New-NvJlUserPad 40950) + @((New-NvJlErr 'across the piece'), (New-NvJlErr 'after'))
    New-NvJlCase 'a line across the first piece' $p
    $p = @(New-NvJlUserPad 40959) + @((New-NvJlErr 'begins in the next piece'))
    New-NvJlCase 'a line that begins in the second piece' $p
    $p = @(New-NvJlUserPad 40960) + @((New-NvJlErr 'at the second piece'))
    New-NvJlCase 'a line that begins at the second piece' $p
    # an error line with 'x' is 31 bytes with its newline
    $p = @(New-NvJlUserPad (40960 - 31)) + @((New-NvJlErr 'x'), (New-NvJlErr 'next'))
    New-NvJlCase 'the newline is the last byte of a piece' $p
    $p = @(New-NvJlErr 'a') + @(New-NvJlUserPad (40959 - 31 - 30)) + @((New-NvJlErr 'b' "`r`n"), (New-NvJlErr 'c' "`r`n"))
    New-NvJlCase 'a CRLF cut between two pieces' $p
    $p = @(New-NvJlPart '{"type":"assistant","message":{"content":[{"type":"text","text":"big reply"}]},"pad":"') + @(New-NvJlFill 100000) + @(New-NvJlPart ('"}' + "`n"), (New-NvJlErr 'after the big one'))
    New-NvJlCase 'a line over two pieces and more' $p
    $p = @(New-NvJlPart '{"type":"user","message":"') + @(New-NvJlFill 100000) + @(New-NvJlPart ('"}' + "`n"), (New-NvJlErr 'after the user line'))
    New-NvJlCase 'a user line over several pieces' $p
    $p = @(New-NvJlHexPart 'EFBBBF') + @(New-NvJlUserPad 40957) + @(New-NvJlErr 'after a mark and a piece')
    New-NvJlCase 'a mark and a line across the first piece' $p
    $p = @()
    foreach ($i in 1..1100) { $p += New-NvJlErr "line $i" }
    New-NvJlCase 'eleven hundred lines over two pieces' $p
    New-NvJlCase 'eleven hundred lines, a tail of them' $p -Max 20000
    $p = @(New-NvJlPart ('{"type":"assistant","message":{"content":[{"type":"text","text":"' + $hangul + '"}]}}' + "`n") 500)
    New-NvJlCase 'five hundred Hangul lines over pieces' $p
    New-NvJlCase 'five hundred Hangul lines, a tail cut in a character' $p -Max 33333

    # --- 1 MB a line -------------------------------------------------------------
    New-NvJlCase 'a line of 1 MB less one' (@(New-NvJlSized 1048575) + @(New-NvJlErr 'after'))
    New-NvJlCase 'a line of exactly 1 MB' (@(New-NvJlSized 1048576) + @(New-NvJlErr 'after'))
    New-NvJlCase 'a line of 1 MB and a byte' (@(New-NvJlSized 1048577) + @(New-NvJlErr 'after'))
    New-NvJlCase 'a line of 1 MB, its CR counted' (@(New-NvJlSized 1048575 "`r`n") + @(New-NvJlErr 'after'))
    New-NvJlCase 'a line of 1 MB and a CR' (@(New-NvJlSized 1048576 "`r`n") + @(New-NvJlErr 'after'))
    New-NvJlCase 'a line of 1 MB and a byte, the last line, no newline' (@(New-NvJlErr 'before') + @(New-NvJlSized 1048577 ''))
    New-NvJlCase 'a line of exactly 1 MB, the last line, no newline' (@(New-NvJlErr 'before') + @(New-NvJlSized 1048576 ''))
    New-NvJlCase 'a user line of 2 MB' (@(New-NvJlErr 'before') + @(New-NvJlUserPad 2000000) + @(New-NvJlErr 'after'))

    # --- 2 MB, the cap the console gives ------------------------------------------
    # first, mid, two user lines of padding, last; each total is the file's size
    $cap = 2097152
    $first = '{"type":"error","message":"first"}'
    $mid = '{"type":"error","message":"mid"}'
    $last = '{"type":"error","message":"last"}'
    foreach ($t in @(@('a file 2 MB less one', ($cap - 1)), @('a file of exactly 2 MB', $cap), @('a file of 2 MB and a byte', ($cap + 1)),
            @('a file of 2 MB and a line''s length, the tail begins on the second line', ($cap + $first.Length + 1)),
            @('a file of 2 MB and a line''s length less one', ($cap + $first.Length)),
            @('a file of 2 MB and a line''s length and one', ($cap + $first.Length + 2)))) {
        $pad = $t[1] - ($first.Length + 1) - ($mid.Length + 1) - ($last.Length + 1)
        $p = @(New-NvJlLine $first) + @(New-NvJlLine $mid) + @(New-NvJlUserPad ([int][math]::Floor($pad / 2))) + @(New-NvJlUserPad ($pad - [int][math]::Floor($pad / 2))) + @(New-NvJlLine $last)
        New-NvJlCase $t[0] $p -Max $cap
    }
    $p = @(New-NvJlLine $first) + @(New-NvJlUserPad 1000000) + @(New-NvJlLine $mid) + @(New-NvJlUserPad 1000000) + @(New-NvJlLine $last)
    New-NvJlCase 'two user lines of 1 MB, the file under the cap' $p -Max $cap
    $p = @(New-NvJlLine $first) + @(New-NvJlUserPad 2200000) + @(New-NvJlLine $last)
    New-NvJlCase 'a file of 2 MB and a half, one huge user line between' $p -Max $cap
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    $null = New-Item -ItemType Directory -Path $script:ChatqLogDir -Force
    $path = Join-Path $script:ChatqLogDir 'job1.jsonl'
    if ($In.file -eq 'log') {
        $ms = New-Object System.IO.MemoryStream
        foreach ($part in @($In.parts)) {
            [byte[]]$bytes = if (Get-NvHas $part 'hex') { ConvertFrom-NvHex ([string]$part.hex) } else { $script:NvUtf8.GetBytes([string]$part.text) }
            for ($i = 0; $i -lt [int]$part.repeat; $i++) { $ms.Write($bytes, 0, $bytes.Length) }
        }
        [IO.File]::WriteAllBytes($path, $ms.ToArray())
    }
    elseif ($In.file -eq 'folder') { $null = New-Item -ItemType Directory -Path $path -Force }
    $got = @(Get-ChatqLogEntries ([pscustomobject]@{ id = 'job1' }) -MaxBytes ([int]$In.max))
    $list = @(foreach ($e in $got) { [ordered]@{ type = [string]$e.Type; text = [string]$e.Text } })
    return [ordered]@{ entries = $list }
}
