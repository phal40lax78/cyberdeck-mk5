# tests/sections/overlay.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# The overlay as the PowerShell side still knows it: what install and uninstall
# tell it and take with them, the scripted-shell test, and cyberdeck's help.
Section 'overlay: what is PowerShell''s'
Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
$ovLock = [System.IO.File]::Open($script:ChatOverlayLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try {
    chatinstall *> $null
    chatuninstall *> $null
    $cmds = [string](Read-TestFile $script:ChatOverlayCmdPath)
    # chatinstall's restart is chatq-cli's, so only with -Cli
    Check 'chatinstall and chatuninstall each tell it' (-not $suiteCli -or ($cmds -match ' restart\n' -and $cmds -match ' stop\n')) ($cmds -replace "`n", ' | ')
}
finally { $ovLock.Dispose() }
Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
# a shell started to run a command: none of the duties
$scr = [ordered]@{
    'none' = @(); '-NoLogo' = @('-NoLogo'); '-Command' = @('-Command', 'Get-Date'); '-command lower' = @('-command', 'x')
    '-c' = @('-c', 'x'); '/Command' = @('/Command', 'x'); '-com' = @('-com', 'x'); '-File' = @('-File', 'a.ps1'); '-f' = @('-f', 'a.ps1')
    '-EncodedCommand' = @('-EncodedCommand', 'AA=='); '-ec' = @('-ec', 'AA=='); '-e' = @('-e', 'AA=='); '-enc' = @('-enc', 'AA==')
    '--command' = @('--command', 'x'); '-NoProfile -Command' = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', 'x')
    '-NoExit -Command' = @('-noexit', '-command', 'x'); '-noe -c' = @('-noe', '-c', 'x'); '-Command then -NoExit' = @('-Command', 'x', '-NoExit')
    '-ExecutionPolicy' = @('-ExecutionPolicy', 'Bypass'); '-ex' = @('-ex', 'Bypass'); '-config' = @('-config', 'x'); '-no' = @('-no')
    '-fi' = @('-fi', 'a.ps1'); '-en' = @('-en', 'AA=='); '-co' = @('-co', 'x'); '-NonInteractive' = @('-NonInteractive')
}
$scrWant = 'none=False,-NoLogo=False,-Command=True,-command lower=True,-c=True,/Command=True,-com=True,-File=True,-f=True,-EncodedCommand=True,-ec=True,-e=True,-enc=True,--command=True,-NoProfile -Command=True,-NoExit -Command=False,-noe -c=False,-Command then -NoExit=True,-ExecutionPolicy=False,-ex=False,-config=False,-no=False,-fi=True,-en=True,-co=False,-NonInteractive=False'
$scrGot = @($scr.Keys | ForEach-Object { "$_=$(Test-ChatShellScripted -Arguments $scr[$_])" }) -join ','
Check 'Test-ChatShellScripted: -Command, -File, -EncodedCommand and their short forms are a script, -NoExit before them a shell' ($scrGot -eq $scrWant) $scrGot
# chatuninstall's stop is no close: a chatinstall after it in the same
# sign-in starts the overlay again (the close as the Rust host keeps it)
$chWas = Read-TestFile $script:ChatOverlayStatePath
[System.IO.File]::WriteAllText($script:ChatOverlayStatePath, '{"closedSignIn":1700000000000}', $utf8)
chatuninstall *> $null
$chUn = (Read-TestFile $script:ChatOverlayStatePath | ConvertFrom-Json).closedSignIn
Restore-TestFile $script:ChatOverlayStatePath $chWas
Check 'chatuninstall lifts a close by hand: a reinstall in this sign-in is not left closed' (-not $suiteCli -or $null -eq $chUn) "$chUn"
# and it takes the Start menu's shortcut the overlay made: this copy's, not
# another folder's of the same name. A shortcut's words are UTF-16 in it, so
# bytes stand in for one here, at an odd offset; the real one is startmenu.rs's test
$smWas = $env:APPDATA
$env:APPDATA = Join-Path $sb 'start-menu'
try {
    $smDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
    [void](New-Item -ItemType Directory -Force $smDir)
    $smLink = Join-Path $smDir 'Cyberdeck Mk.5.lnk'
    $smMade = Get-ChatqNativeFile 'start-menu.json'
    [void](New-Item -ItemType Directory -Force (Split-Path $smMade -Parent))
    $smPut = { param($data) [System.IO.File]::WriteAllBytes($smLink, [byte[]](@(76) + [System.Text.Encoding]::Unicode.GetBytes("x --start `"$data`" y"))) }
    & $smPut (Join-Path $script:ChatRoot 'data')
    chatuninstall *> $null
    $smUnmade = Test-Path -LiteralPath $smLink
    Set-Content -LiteralPath $smMade -Value '{}'
    $smSaid = (chatuninstall *>&1 | Out-String -Width 300)
    $smMine = Test-Path -LiteralPath $smLink
    $smMark = Test-Path -LiteralPath $smMade
    Set-Content -LiteralPath $smMade -Value '{}'
    & $smPut 'C:\another\data'
    chatuninstall *> $null
    $smOther = Test-Path -LiteralPath $smLink
}
finally { $env:APPDATA = $smWas }
Check 'chatuninstall takes the Start menu''s Cyberdeck Mk.5 the overlay made, and says so; one it did not make, or another folder''s, stays' (
    $smUnmade -and -not $smMine -and -not $smMark -and $smOther -and $smSaid -like '*removed Cyberdeck Mk.5 from the Start menu*') "$smUnmade / $smMine $smMark / $smOther / $smSaid"
# charlie is cyberdeck's name from 0.10.11 to 0.11.10, and a profile, a
# habit or a script may still type it: an alias, the same command
$alCmd = Get-Command charlie -EA SilentlyContinue
$alGlobal = Get-Alias -Name charlie -Scope Global -EA SilentlyContinue
$alHelp = Get-Help charlie -EA SilentlyContinue
Check 'charlie still works: Get-Command finds the alias of cyberdeck, set Global, and Get-Help cyberdeck''s help' (
    $alCmd -and $alCmd.CommandType -eq 'Alias' -and $alCmd.ResolvedCommand.Name -eq 'cyberdeck' -and
    $alGlobal -and $alGlobal.Definition -eq 'cyberdeck' -and
    $alHelp -and $alHelp.Name -eq 'cyberdeck' -and "$($alHelp.Synopsis)" -like 'A small always-on-top panel*') "$($alCmd.CommandType) $($alCmd.Definition) / global $($alGlobal.Definition) / $($alHelp.Name)"
# the name it had before cyberdeck was swapped, not aliased
Check 'chatoverlay, the name before cyberdeck, is no command' (-not (Get-Command chatoverlay -EA SilentlyContinue)) "$((Get-Command chatoverlay -EA SilentlyContinue).CommandType)"
# and nothing else in the code says it: the alias and the help's note of it
# keep it - each matched by its text, wherever it moves - and each is still
# there; and the old extension ID, which Get-ChatExtensionInstalled looks for
$oldKept = 'Set-Alias -Name charlie -Value cyberdeck', 'charlie, its name from', 'charlie-and-the-chat-factory)-'
$oldSeen = @{}
$oldLeft = @(foreach ($oldFile in @(Get-ChildItem -LiteralPath (Join-Path $root 'src') -Filter '*.ps1') + @(Get-Item -LiteralPath (Join-Path $root 'Chat-Session-Agent-Mk5.ps1'))) {
        $oldN = 0
        foreach ($oldRest in [System.IO.File]::ReadAllLines($oldFile.FullName, $utf8)) {
            $oldN++
            foreach ($oldK in $oldKept) { if ($oldRest.Contains($oldK)) { $oldSeen[$oldK] = $true; $oldRest = $oldRest.Replace($oldK, '') } }
            if ($oldRest.Contains('charlie')) { "$($oldFile.Name):$oldN" }
        }
    })
Check 'the code says charlie only in the alias and the help''s note' (
    -not $oldLeft.Count -and $oldSeen.Count -eq $oldKept.Count) "left in $($oldLeft -join ', ') / $($oldSeen.Count) of $($oldKept.Count) kept"

# 0.12.0: Windows has one host and one panel, the Rust ones - cyberdeck has
# no -Panel and no -Host, and what config.json and the shell's environment say
# of PowerShell's host or the WPF panel is read and ignored there (said once a
# version in overlay.log).
$gnPanel = try { cyberdeck -Panel native *> $null; 'took' } catch { 'refused' }
$gnHost = try { cyberdeck -Host rust *> $null; 'took' } catch { 'refused' }
$gnParams = (Get-Command cyberdeck).Parameters
Check 'cyberdeck has no -Panel and no -Host: both refused, no parameter of either name' (
    $gnPanel -eq 'refused' -and $gnHost -eq 'refused' -and -not $gnParams.ContainsKey('Panel') -and -not $gnParams.ContainsKey('HostKind') -and -not $gnParams.ContainsKey('Host')) "$gnPanel $gnHost"
# -ServiceStatus: its help, an example and a line on the cheat sheet (what it
# saves and says is native/overlay/cli/tests/deck.rs)
$ssHelp = (Get-Help cyberdeck -Parameter ServiceStatus | Out-String)
$ssEx = (Get-Help cyberdeck -Examples | Out-String)
if (-not $suiteCli) { Write-Host '  skip  overlay: chat''s cheat sheet is chatq-cli''s - no -Cli <exe> given' -ForegroundColor Yellow }
Check '-ServiceStatus has help and an example, and a line on the cheat sheet' (
    $ssHelp -like '*status.claude.com*' -and $ssEx -like '*cyberdeck -ServiceStatus off*' -and
    (-not $suiteCli -or (chat *>&1 | Out-String) -like '*cyberdeck -ServiceStatus on|off*')) "$ssHelp"
