<#
Smoke of tests/live/console-kit.ps1: the native console on a sandbox with two
chats. It stands in for the first steps of TESTING.md's console section (open
the console, open the new-chat form, type in the prompt box, press Esc; search
a chat and pick it, which asks for its card), with no real
input: the real chatq-overlay.exe as `--console`, cloaked and never in front,
driven by CHATQ_CONSOLE_DRIVE (native/overlay/src/console/drive.rs) and read
back by `text <id>`.

  powershell -File tests\live\console-smoke.ps1 [-Only smoke.1] [-List] [-Exe <chatq-overlay.exe>]

Without -Exe it builds native\overlay\target\live (cargo waits on any other
build's lock). Artifacts: data\live\console-smoke\<box>\data. What stays by
hand: that real keys reach the prompt box's TextInput, and how it looks.
#>
param([string[]]$Only, [switch]$List, [string]$Exe)
. (Join-Path $PSScriptRoot 'console-kit.ps1')

Add-ConsoleScenario 'smoke.1' 'open the console on two chats, set a new chat''s prompt, read it back, press esc to shut the form, tell it back; then search a chat and pick it, which asks for its card and leaves the console up' {
    $id = 'smoke.1'
    $null = New-ConsoleSandbox 'one'
    $a = New-ConsoleChat -Title 'first chat'
    $b = New-ConsoleChat -Title 'second chat'
    Write-ConsoleSnap
    $p = Start-ConsoleProc
    $up = Wait-ConsoleUi $p
    $w = Get-ConsoleUi
    $painted = Wait-ConsoleFor { [int](Get-ConsoleText 'paints') -ge 1 } 8000
    $win = Get-ConsoleWindow $p
    Assert-Console $id ($up -and $w.pid -eq $p.Id -and $w.shown -eq $true -and (Get-ConsoleLog) -match "console $($p.Id) started") "word $(ConvertTo-Json $w -Compress)"
    Assert-Console $id ($win.Found -and $painted -and $win.Cloaked -and $win.Rect[2] -ge 340 -and $win.Rect[3] -gt 300) "window found $($win.Found) painted $painted cloaked $($win.Cloaked) rect $($win.Rect -join ',')"
    $rows = Wait-ConsoleFor { (Get-ConsoleText 'rows') -eq '2' } 8000
    Assert-Console $id ($rows -and (Get-ConsoleText 'compose') -eq 'none') "rows $(Get-ConsoleText 'rows') compose $(Get-ConsoleText 'compose')"
    Send-ConsoleDrive "click newin:$($script:CS.Data)"
    Assert-Console $id ((Get-ConsoleText 'compose') -like "new`t*" -and (Get-ConsoleText 'folder') -eq $script:CS.Data -and (Get-ConsoleText 'focus') -eq 'prompt') "a project's + opens the new-chat form for its folder, the prompt has the keys: compose [$(Get-ConsoleText 'compose')] folder [$(Get-ConsoleText 'folder')] focus [$(Get-ConsoleText 'focus')]"
    Send-ConsoleDrive 'set prompt hello  from the kit'
    Assert-Console $id ((Get-ConsoleText 'prompt') -eq 'hello  from the kit') "prompt [$(Get-ConsoleText 'prompt')]"
    # Esc shuts the form's sheet, then clears a search; it never ends the console, its host's `back` does
    Send-ConsoleDrive 'key esc'
    $sheet = Get-ConsoleText 'sheet'
    Assert-Console $id (-not $p.HasExited -and $sheet -eq '' -and (Get-ConsoleText 'compose') -eq 'none') "Esc with the form up shuts it, the console stays: sheet [$sheet]"
    Send-ConsoleDrive 'set search first'
    Send-ConsoleDrive 'key esc'
    Assert-Console $id (-not $p.HasExited -and (Get-ConsoleText 'search') -eq '') "Esc with a search clears it, the console stays: search [$(Get-ConsoleText 'search')]"
    Send-ConsoleDrive 'key esc'
    Assert-Console $id (-not $p.WaitForExit(1500)) "Esc with no sheet and no search does nothing: exited $($p.HasExited)"
    Send-ConsoleLine $p 'back'
    $gone = $p.WaitForExit(10000)
    Assert-Console $id ($gone -and $p.ExitCode -eq 0 -and (Test-ConsoleStopped $p 'back') -and -not (Get-ConsoleUi).shown) "gone $gone exit $($p.ExitCode) / $((Get-ConsoleLog).TrimEnd() -split "`n" | Select-Object -Last 1)"
    # a chat is listed only for a search; a pick asks the panel for its card, the console staying beside it
    $p = Start-ConsoleProc
    $null = Wait-ConsoleUi $p
    $null = Wait-ConsoleFor { (Get-ConsoleText 'rows') -eq '2' } 8000
    Send-ConsoleDrive 'set search second'
    Send-ConsoleDrive "pick $($b.Key)"
    $sent = Wait-ConsoleFor { (Get-ConsoleVerbs 'write') -eq 1 } 6000
    $f = Join-Path $script:CS.Data 'console-write.json'
    $asked = if ([IO.File]::Exists($f)) { [IO.File]::ReadAllText($f) | ConvertFrom-Json } else { $null }
    Assert-Console $id ($sent -and -not $p.WaitForExit(1500) -and $asked.sessionId -eq $b.Id) "pick asks for the card and the console stays up: console-write.json [$($asked.sessionId)], write verbs $(Get-ConsoleVerbs 'write'), exited $($p.HasExited)"
    Send-ConsoleLine $p 'back'
    $null = $p.WaitForExit(10000)
    Write-ConsoleHand $id 'a real key reaching the prompt box (TextInput) and how the window looks stay by hand'
}

exit (Invoke-ConsoleScenarios -Name 'console-smoke' -Only $Only -List:$List -Exe $Exe)
