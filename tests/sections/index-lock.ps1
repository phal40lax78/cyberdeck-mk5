# tests/sections/index-lock.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# --- data/index.lock (Sync-ChatIndex, Remove-ChatIndexRow) ------------------
Section 'the chat index''s writers'

# a Claude home, an index and a tombstone file of this section's own
$ilDir = Join-Path $sb 'index-lock'
$ilHome = Join-Path $ilDir 'claude'
$null = New-Item -ItemType Directory -Path (Join-Path $ilDir 'data'), (Join-Path $ilHome 'projects') -Force
$ilWasIndex = $script:ChatIndexPath
$ilWasTomb = $script:ChatTombPath
$ilWasHome = $script:ChatClaudeHome
$ilWasRoot = $script:ChatProviders['claude'].Root
$ilWasDescribe = $script:ChatProviders['claude'].Describe
$ilLock = Join-Path (Join-Path $ilDir 'data') 'index.lock'
$ilA = 'c0c0c0c0-0000-4000-8000-00000000000a'
$ilB = 'c0c0c0c0-0000-4000-8000-00000000000b'
function New-IlChat([string]$Id, [string]$Title) { New-FakeChat $projA $Id $Title 1 @($Title) -HomeDir $ilHome }
function Reset-Il {
    Get-ChildItem -LiteralPath (Join-Path $ilHome 'projects') | Remove-Item -Recurse -Force
    Remove-Item -LiteralPath $script:ChatIndexPath -Force -EA SilentlyContinue
}
function Get-IlTitles { (@(Get-ChatIndex | ForEach-Object Title) -join '|') }
# another writer, on a thread of its own, holding the lock from now on: once
# $Go is set it waits long enough for a read made ahead of the lock to have been
# made, saves $Text over the index and lets go
function Start-IlWriter([string]$Text) {
    $go = [System.Threading.ManualResetEventSlim]::new()
    $held = [System.IO.File]::Open($ilLock, 'OpenOrCreate', 'ReadWrite', 'None')
    $ps = [powershell]::Create().AddScript({
            param($Go, $Held, [string]$Path, [string]$Text)
            try {
                if ($Go.Wait(30000)) {
                    Start-Sleep -Milliseconds 500
                    [System.IO.File]::WriteAllText($Path, $Text)
                }
            }
            finally { $Held.Dispose() }
        }).AddArgument($go).AddArgument($held).AddArgument($script:ChatIndexPath).AddArgument($Text)
    @{ Go = $go; Ps = $ps; Run = $ps.BeginInvoke() }
}
function Stop-IlWriter($Writer) {
    $Writer.Go.Set()
    $null = $Writer.Ps.EndInvoke($Writer.Run)
    $Writer.Ps.Dispose()
}
$ilOther = [pscustomobject]@{ Provider = 'gemini'; Path = 'X:\il\other.jsonl'; Size = 1; Mtime = 1; Id = 'il-other'; Title = 'Other provider'; Titled = 'auto'; Group = 'g'; Hidden = $false; When = (Get-Date).ToString('o'); First = @(); Last = @() }
try {
    $script:ChatIndexPath = Join-Path (Join-Path $ilDir 'data') 'chat-index.csv'
    $script:ChatTombPath = Join-Path (Join-Path $ilDir 'data') 'rewritten.txt'
    $script:ChatClaudeHome = $ilHome
    $script:ChatProviders['claude'].Root = Join-Path $ilHome 'projects'
    # another writer's work, done once: between the scan's read of the index
    # and its save, as the first chat read this pass is described
    $script:ilBetween = $null
    $script:ChatProviders['claude'].Describe = {
        param($File)
        if ($script:ilBetween) { $do = $script:ilBetween; $script:ilBetween = $null; & $do }
        & $ilWasDescribe $File
    }

    Reset-Il
    $script:ilPathA = New-IlChat $ilA 'To be deleted'
    $null = Sync-ChatIndex -Provider claude
    $null = New-IlChat $ilB 'The new one'
    $script:ilBetween = { Remove-Item -LiteralPath $script:ilPathA -Force; Remove-ChatIndexRow $script:ilPathA }
    $ilGot = @(Sync-ChatIndex -Provider claude)
    Check 'a row removed during the scan stays removed' ((Get-IlTitles) -eq 'The new one' -and $ilGot.Count -eq 1) "$(Get-IlTitles) / $($ilGot.Count)"

    Reset-Il
    $null = New-IlChat $ilA 'Stays'
    $script:ilPathB = New-IlChat $ilB 'Gone before the save'
    # Describe has read it by the time the file goes: the other chat's turn
    $script:ilSeen = 0
    $script:ChatProviders['claude'].Describe = {
        param($File)
        $rec = & $ilWasDescribe $File
        if (++$script:ilSeen -eq 2) { Remove-Item -LiteralPath $script:ilPathB -Force }
        $rec
    }
    $null = Sync-ChatIndex -Provider claude
    Check 'a chat deleted before its first save gets no row' ((Get-IlTitles) -eq 'Stays') (Get-IlTitles)
    $script:ChatProviders['claude'].Describe = {
        param($File)
        if ($script:ilBetween) { $do = $script:ilBetween; $script:ilBetween = $null; & $do }
        & $ilWasDescribe $File
    }

    Reset-Il
    $null = New-IlChat $ilA 'Mine'
    $script:ilBetween = { Save-ChatIndex @($ilOther) }
    $null = Sync-ChatIndex -Provider claude
    Check 'another provider''s row added during the scan is kept' ((Get-IlTitles) -eq 'Other provider|Mine') (Get-IlTitles)

    Reset-Il
    $null = New-IlChat $ilA 'Mine'
    Save-ChatIndex @($ilOther)
    # a Size that is no number: the whole index reads as nothing
    $script:ilBetween = { [System.IO.File]::WriteAllText($script:ChatIndexPath, "`"Provider`",`"Path`",`"Size`",`"Mtime`"`r`n`"gemini`",`"x`",`"x`",`"1`"`r`n", $utf8) }
    $null = Sync-ChatIndex -Provider claude
    Check 'a read again that fails keeps the other providers'' rows' ((Get-IlTitles) -eq 'Other provider|Mine') (Get-IlTitles)

    # what the lock's holder saves while a writer waits for it is read by that
    # writer, so it reads only once it has the lock
    Reset-Il
    Save-ChatIndex @($ilOther)
    $ilText = [System.IO.File]::ReadAllText($script:ChatIndexPath)
    Reset-Il
    $script:ilPathA = New-IlChat $ilA 'Mine'
    $script:ilWriter = Start-IlWriter $ilText
    $script:ilBetween = { $script:ilWriter.Go.Set() }
    try { $null = Sync-ChatIndex -Provider claude }
    finally { Stop-IlWriter $script:ilWriter }
    Check 'a sync reads the index again only once it has the lock' ((Get-IlTitles) -eq 'Other provider|Mine') (Get-IlTitles)

    $ilRows = @(Get-ChatIndex)
    Save-ChatIndex @($ilRows + [pscustomobject]@{ Provider = 'gemini'; Path = 'X:\il\added.jsonl'; Size = 1; Mtime = 1; Id = 'il-added'; Title = 'Added'; Titled = 'auto'; Group = 'g'; Hidden = $false; When = (Get-Date).ToString('o'); First = @(); Last = @() })
    $ilText = [System.IO.File]::ReadAllText($script:ChatIndexPath)
    Save-ChatIndex $ilRows
    $script:ilWriter = Start-IlWriter $ilText
    try {
        $script:ilWriter.Go.Set()
        Remove-ChatIndexRow $script:ilPathA
    }
    finally { Stop-IlWriter $script:ilWriter }
    Check 'and a removal reads it only then' ((Get-IlTitles) -eq 'Other provider|Added') (Get-IlTitles)

    Reset-Il
    $script:ilPathA = New-IlChat $ilA 'Held over'
    $ilHeld = [System.IO.File]::Open($ilLock, 'OpenOrCreate', 'ReadWrite', 'None')
    try {
        $ilClock = [Diagnostics.Stopwatch]::StartNew()
        $null = Sync-ChatIndex -Provider claude
        $ilSync = $ilClock.Elapsed.TotalSeconds
        $ilSynced = Get-IlTitles
        $ilClock.Restart()
        Remove-ChatIndexRow $script:ilPathA
        $ilRemove = $ilClock.Elapsed.TotalSeconds
    }
    finally { $ilHeld.Dispose() }
    Check 'a lock held elsewhere delays a sync''s save about 3 s and does not stop it' ($ilSync -ge 2.9 -and $ilSynced -eq 'Held over') "$ilSync s / $ilSynced"
    Check 'and a removal the same' ($ilRemove -ge 2.9 -and -not (Get-IlTitles)) "$ilRemove s / $(Get-IlTitles)"

    Reset-Il
    $script:ilPathA = New-IlChat $ilA 'Free after'
    $null = Sync-ChatIndex -Provider claude
    Remove-ChatIndexRow $script:ilPathA
    $ilFree = $false
    try { [System.IO.File]::Open($ilLock, 'OpenOrCreate', 'ReadWrite', 'None').Dispose(); $ilFree = $true } catch {}
    Check 'both writers leave the lock free' $ilFree
}
finally {
    $script:ChatIndexPath = $ilWasIndex
    $script:ChatTombPath = $ilWasTomb
    $script:ChatClaudeHome = $ilWasHome
    $script:ChatProviders['claude'].Root = $ilWasRoot
    $script:ChatProviders['claude'].Describe = $ilWasDescribe
    $script:ilBetween = $null
    $script:ChatIndexStamp = $null
    $script:ChatIndexCache = @()
}
