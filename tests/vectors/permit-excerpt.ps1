# tests/vectors/permit-excerpt.ps1: native/vectors/permit-excerpt.json, what a
# card shows of a permission request (Get-ChatqPermitExcerpt, src/permit.ps1).
# Read by native/overlay/collect/tests/excerpt.rs: the desk device's link
# builds its permit cards with the Rust port (chatq_core::permitcard).
#
# A case is {tool, inputRaw, cwd}: inputRaw is the text of the call's input,
# read with ConvertFrom-Json as Send-ChatqPermitAlert reads a request's.

function New-NvExcerptCase([string]$Name, [string]$Tool, [string]$InputRaw, [string]$Cwd = 'C:\work\web') {
    return [ordered]@{ name = $Name; input = [ordered]@{ tool = $Tool; inputRaw = $InputRaw; cwd = $Cwd } }
}

Register-NvVector -Name 'permit-excerpt' -About 'Get-ChatqPermitExcerpt (src/permit.ps1) of input.tool, input.inputRaw read with ConvertFrom-Json (null where it does not parse) and input.cwd -> {what, detail, hidden}. Rust: chatq_core::permitcard' -Cases {
    $nl = '\n'
    $pair = [string][char]0xD83D + [char]0xDE00
    $c = { param($n, $t, $raw, $cwd = 'C:\work\web') New-NvExcerptCase $n $t $raw $cwd }
    $bash = { param($cmd, $desc = 'run it') '{"command":"' + $cmd + '","description":"' + $desc + '"}' }

    & $c 'bash: a command and its description' 'Bash' (& $bash 'npm test' 'run the unit tests')
    & $c 'bash: the tool name in another case' 'bASH' (& $bash 'ls')
    & $c 'bash: eight lines, CRLF' 'Bash' (& $bash ((1..8 | ForEach-Object { "l$_" }) -join '\r\n'))
    & $c 'bash: nine lines' 'Bash' (& $bash ((1..9 | ForEach-Object { "l$_" }) -join $nl))
    & $c 'bash: a lone CR stays' 'Bash' (& $bash 'a\rb')
    & $c 'bash: 400 characters' 'Bash' (& $bash ('a ' * 200))
    & $c 'bash: 401 characters' 'Bash' (& $bash (('a ' * 200) + 'b'))
    & $c 'bash: a pair at the 400 cut' 'Bash' (& $bash (('a' * 399) + $pair + 'tail'))
    & $c 'bash: a pair at the description''s 80 cut' 'Bash' (& $bash 'ls' (('d' * 79) + $pair + 'tail'))
    & $c 'bash: a long description is not hidden' 'Bash' (& $bash 'ls' ('words ' * 30))
    & $c 'bash: a secret in the command' 'Bash' (& $bash 'curl -H \"Authorization: Bearer abc123\" x')
    & $c 'bash: a secret in the description alone' 'Bash' (& $bash 'ls' 'use token=abc123')
    & $c 'bash: no command' 'Bash' '{}'
    & $c 'bash: a command that is a number' 'Bash' '{"command":12}'
    & $c 'bash: a command that is a list' 'Bash' '{"command":["a","b"]}'
    & $c 'bash: names in another case' 'Bash' '{"Command":"ls","DESCRIPTION":"d"}'
    & $c 'bash: outside the sandbox' 'Bash' '{"command":"ls","dangerouslyDisableSandbox":true}'
    & $c 'bash: the sandbox kept' 'Bash' '{"command":"ls","dangerouslyDisableSandbox":false}'
    & $c 'patch: a line per file, then the patch' 'apply_patch' '{"command":"*** Begin Patch\n*** Update File: C:/work/web/src/a.ts\n*** Move to: src/b.ts\n@@\n-a\n+b\n*** Add File: c.txt\n+x\n*** Delete File: d\n*** End Patch"}'
    & $c 'patch: CRLF and spaces' 'apply_patch' '{"command":"*** Begin Patch\r\n  *** Add File:   a b.txt  \r\n+x\r\n*** End Patch\r\n"}'
    & $c 'patch: a line it does not know' 'apply_patch' '{"command":"*** Begin Patch\n*** Add File: a\n*** Rename: b\n*** End Patch"}'
    & $c 'patch: a file with no name' 'apply_patch' '{"command":"*** Begin Patch\n*** Add File: \n*** End Patch"}'
    & $c 'patch: its files past the cut' 'apply_patch' ('{"command":"*** Begin Patch\n' + ((1..30 | ForEach-Object { "*** Delete File: src/folder/file-$_.rs\n" }) -join '') + '*** End Patch"}')
    & $c 'powershell: a command' 'PowerShell' (& $bash 'Get-ChildItem' 'list')

    & $c 'edit: a path in the folder' 'Edit' '{"file_path":"C:/work/web/src/a.ts","old_string":"a\nb","new_string":"c"}'
    & $c 'edit: the folder in another case' 'Edit' '{"file_path":"c:\\WORK\\Web\\a.ts","old_string":"a","new_string":"b\r\nc"}'
    & $c 'edit: a path outside the folder' 'Edit' '{"file_path":"C:/work/webby/a.ts","old_string":"a","new_string":"b"}'
    & $c 'edit: no folder' 'Edit' '{"file_path":"C:\\x\\a.ts","old_string":"","new_string":""}' ''
    & $c 'edit: a long new text with a pair at 200' 'Edit' ('{"file_path":"C:\\work\\web\\a","old_string":"x","new_string":"' + ('n' * 199) + $pair + 'tail"}')
    & $c 'edit: every place the old text is in' 'Edit' '{"file_path":"a","old_string":"false","new_string":"true","replace_all":true}'
    & $c 'edit: replace_all false is one place' 'Edit' '{"file_path":"a","old_string":"false","new_string":"true","replace_all":false}'
    & $c 'multiedit: the second edit is of every place' 'MultiEdit' '{"file_path":"a","edits":[{"old_string":"x","new_string":"y"},{"old_string":"p","new_string":"q","replace_all":true}]}'
    & $c 'edit: a secret in the new text' 'Edit' '{"file_path":".env","old_string":"x","new_string":"API_KEY=sk_live_abc"}'
    & $c 'edit: nothing' 'Edit' '{}'
    & $c 'multiedit: two edits' 'MultiEdit' '{"file_path":"C:\\work\\web\\a","edits":[{"old_string":"a\nb","new_string":"first"},{"old_string":"c","new_string":"d\ne\nf"}]}'
    & $c 'multiedit: no edits' 'MultiEdit' '{"file_path":"C:\\work\\web\\a"}'
    & $c 'multiedit: an empty list' 'MultiEdit' '{"file_path":"C:\\work\\web\\a","edits":[]}'

    & $c 'edit: a new text of 200 characters is whole' 'Edit' ('{"file_path":"a","old_string":"x","new_string":"' + ('n' * 200) + '"}')
    & $c 'multiedit: one edit in a list' 'MultiEdit' '{"file_path":"a","edits":[{"old_string":"x","new_string":"y"}]}'

    & $c 'write: 200 characters are whole' 'Write' ('{"file_path":"no-such-nv","content":"' + ('a' * 200) + '"}')
    & $c 'write: 201 characters are not' 'Write' ('{"file_path":"no-such-nv","content":"' + ('a' * 201) + '"}')
    & $c 'write: a new file' 'Write' '{"file_path":"C:\\work\\web\\no-such-nv\\a.txt","content":"one\ntwo"}'
    & $c 'write: what is there already' 'Write' '{"file_path":".","content":"x"}'
    & $c 'write: no content' 'Write' '{"file_path":"C:\\work\\web\\no-such-nv\\a"}'
    & $c 'write: no path' 'Write' '{"content":"abc"}'
    & $c 'write: a network path' 'Write' '{"file_path":"\\\\server\\share\\a","content":"x"}'
    & $c 'write: a network path with slashes' 'Write' '{"file_path":"//server/share/a","content":"x"}'
    & $c 'write: 1023 bytes' 'Write' ('{"file_path":"q:/no-such-nv","content":"' + ('a' * 1023) + '"}')
    & $c 'write: 1280 bytes round half up' 'Write' ('{"file_path":"no-such-nv","content":"' + ('a' * 1280) + '"}')
    & $c 'write: bytes of UTF-8' 'Write' ('{"file_path":"no-such-nv","content":"' + ('\uD55C' * 700) + '"}')

    & $c 'notebook: a new source' 'NotebookEdit' '{"notebook_path":"n.ipynb","cell_id":"c1","new_source":"print(1)"}'
    & $c 'notebook: a cell id and a mode' 'NotebookEdit' '{"notebook_path":"C:\\work\\web\\n.ipynb","cell_id":"abc","edit_mode":"replace"}'
    & $c 'notebook: cell number 0' 'NotebookEdit' '{"notebook_path":"n.ipynb","cell_number":0}'
    & $c 'notebook: no cell' 'NotebookEdit' '{"notebook_path":"n.ipynb","cell_id":""}'

    & $c 'webfetch: a url and a prompt' 'WebFetch' '{"url":"https://example.com/a","prompt":"sum it up"}'
    & $c 'webfetch: user info in the url' 'WebFetch' '{"url":"https://me:pw@example.com/a"}'
    & $c 'webfetch: a long url and prompt' 'WebFetch' ('{"url":"https://example.com/' + ('p/' * 250) + '","prompt":"' + ('why ' * 40) + '"}')

    & $c 'other: compact JSON' 'Glob' '{"pattern":"**/*.ts","n":3,"ok":true,"none":null,"list":[1,"a"],"o":{}}'
    & $c 'other: characters JSON escapes' 'Grep' '{"pattern":"<a href=''x''>&\"\\\t"}'
    & $c 'other: a secret' 'Grep' '{"token":"abc123def"}'
    & $c 'other: past 300' 'Glob' ('{"pattern":"' + ('x ' * 160) + '"}')
    & $c 'other: a pair at the 300 cut' 'Glob' ('{"p":"' + ('a' * 293) + $pair + 'tail"}')
    & $c 'other: nested past the depth' 'Task' '{"a":{"b":{"c":{"d":{"e":{"f":{"g":1,"h":[1,2]}}}}}}}'
    & $c 'other: lists past the depth' 'Task' '{"a":[[[[[[[1,2],3]]]]]]}'

    & $c 'malformed: bash' 'Bash' '{"command":'
    & $c 'malformed: edit' 'Edit' 'not json'
    & $c 'malformed: write' 'Write' '{"file_path":"a",'
    & $c 'malformed: other' 'Glob' '{{'
} -Expect {
    param($In, $Name)
    $inObj = try { [string]$In.inputRaw | ConvertFrom-Json } catch { $null }
    $ex = Get-ChatqPermitExcerpt ([string]$In.tool) $inObj ([string]$In.cwd)
    return [ordered]@{ what = [string]$ex.What; detail = [string]$ex.Detail; hidden = [bool]$ex.Hidden }
}
