<#
Stands in for the by-hand panel half of docs/testing-by-hand.md "New chat from
the overlay" step 4: in Panel view a vertical pull on a folder's divider opens a
slot with "+", and a click on it is a new chat in that folder.
Overlay half only: the window's
answer is faked by this script (an open-answer/<id>.json file), no VS Code
window sees anything.

Run:   powershell -NoProfile -ExecutionPolicy Bypass -File tests/live/overlay-new-chat.ps1 [-Only new-chat.4] [-List] [-Exe <chatq-overlay.exe>]
The exe is the live target dir's (built first when older than the sources).

Safety: a real chatq-overlay.exe, cloaked, on a sandbox under data/live/
overlay-new-chat/<name>/data (never the real data/), with CHATQ_CODE at a
stub code.cmd that records its arguments and opens nothing, CHATQ_OPEN=native.
The folders are real temp dirs under the sandbox. The panel is moved only by
its own CHATQ_PANEL_DRIVE lines (pull-press, pull-move, pull-release,
new-click, row-press, row-move, row-release): no real mouse, keyboard or
foreground.

What is read back: <data>/open-request (kind newchat, cwd, no sessionId), the
stub's args file, <data>/open-answer/<id>.json (the claim written here, the
overlay's given-up), <data>/overlay-cmd (the `opened <key> <code> none` line
the panel sends its host, which the host logs as `open: new ended <code>` in
overlay.log: no host runs here, so that line is read as sent) and
<data>/logs/watcher.log (`new (chip) <id8>: -> <word>`).
Exit code = the number of FAIL lines.
#>
param([string[]]$Only, [switch]$List, [string]$Exe, [switch]$Keep)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')

$script:NcExe = $Exe

# a Panel-view overlay on a sandbox with folders A (two chats) and B (one), CHATQ_CODE a recording stub
function Start-NcRig {
    param([string]$Name)
    $sb = New-LiveSandbox $Name
    $work = Join-Path $sb.Root 'work'
    $bin = Join-Path $sb.Root 'bin'
    $a = Join-Path $work 'FolderA'
    $b = Join-Path $work 'FolderB'
    foreach ($d in $a, $b, $bin) { New-Item -ItemType Directory -Force $d | Out-Null }
    $calls = Join-Path $bin 'code-calls.txt'
    $code = Join-Path $bin 'code.cmd'
    [IO.File]::WriteAllText($code, ("@echo off`r`necho %* >> `"$calls`"`r`nexit /b 0`r`n"), [Text.Encoding]::ASCII)
    $rows = @(
        (New-LiveRow -Title 'a one' -Project 'foldera' -Cwd $a -SessionId 'aaaaaaaa-0000-4000-8000-000000000001'),
        (New-LiveRow -Title 'a two' -Project 'foldera' -Cwd $a -SessionId 'aaaaaaaa-0000-4000-8000-000000000002'),
        (New-LiveRow -Title 'b one' -Project 'folderb' -Cwd $b -SessionId 'bbbbbbbb-0000-4000-8000-000000000001'))
    Write-LiveSnap $sb -Rows $rows
    $env1 = @{ CHATQ_CODE = $code; CHATQ_OPEN = 'native'; CHATQ_CHIP_CONSOLE = 'off'; CHATQ_NOFRONT = '1' }
    $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:NcExe -State @{ disguise = $true } -Env $env1
    [pscustomobject]@{ Ov = $ov; Sb = $sb; A = $a; B = $b; Calls = $calls
        Req = (Join-Path $sb.Data 'open-request'); Answers = (Join-Path $sb.Data 'open-answer')
        Cmd = (Join-Path $sb.Data 'overlay-cmd'); Watcher = (Join-Path $sb.Data 'logs\watcher.log'); Rows = $rows }
}

# pull a folder's divider dy units, let go, and the slot is open
function Open-NcSlot {
    param($Rig, [string]$Folder, [double]$Dy)
    $ov = $Rig.Ov
    $ok = (Send-LiveDrive $ov "pull-press $Folder" -SettleMs 300)
    $ok = $ok -and (Send-LiveDrive $ov "pull-move $Dy" -SettleMs 300)
    $ok -and (Send-LiveDrive $ov 'pull-release' -SettleMs 1200)
}

# the open-request as an object, waited for
function Wait-NcRequest {
    param($Rig, [int]$Timeout = 8000)
    $m = Wait-LiveLog -Path $Rig.Req -Pattern '"id"\s*:\s*"[^"]+"' -Timeout $Timeout -Overlay $Rig.Ov
    if (-not $m) { return $null }
    try { (Read-LiveFile $Rig.Req) | ConvertFrom-Json } catch { $null }
}

# a window's word on the request, written whole through a rename (as the extension does)
function Write-NcAnswer {
    param($Rig, [string]$Id, [string]$What, [string]$By = 'window')
    New-Item -ItemType Directory -Force $Rig.Answers | Out-Null
    $f = Join-Path $Rig.Answers "$Id.json"
    $tmp = "$f.tmp"
    $at = [DateTime]::UtcNow.ToString('o')
    [IO.File]::WriteAllText($tmp, ('{{"v":1,"id":"{0}","by":"{1}","pid":4242,"what":"{2}","at":"{3}"}}' -f $Id, $By, $What, $at))
    for ($i = 0; ; $i++) {
        try { Move-Item -LiteralPath $tmp -Destination $f -Force -ErrorAction Stop; break }
        catch { if ($i -ge 40) { throw }; Start-Sleep -Milliseconds 50 }
    }
}

function Get-NcWhat {
    param($Rig, [string]$Id)
    $f = Join-Path $Rig.Answers "$Id.json"
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    try { ((Read-LiveFile $f) | ConvertFrom-Json) } catch { $null }
}

# the request's shape: kind newchat, the folder's cwd, no sessionId; the stub saw `-n <folder>`
function Test-NcRequest {
    param($Id, $Rig, $Req, [string]$Folder)
    $cwdOk = $Req -and ([string]$Req.cwd).TrimEnd('\', '/') -ieq $Folder.TrimEnd('\', '/')
    Check "$Id.request" ([bool]($Req -and $Req.kind -eq 'newchat' -and $cwdOk -and -not ($Req.PSObject.Properties.Name -contains 'sessionId') -and $Req.id)) "kind=$($Req.kind) cwd=$($Req.cwd) want $Folder sessionId=$($Req.PSObject.Properties.Name -contains 'sessionId')"
    $calls = $null
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ($t.ElapsedMilliseconds -lt 6000) {
        $calls = Read-LiveFile $Rig.Calls
        if ($calls) { break }
        Write-LiveSnap $Rig.Sb
        Start-Sleep -Milliseconds 100
    }
    $want = [regex]::Escape($Folder.TrimEnd('\', '/'))
    Check "$Id.stub" ([bool]([regex]::IsMatch([string]$calls, "-n\s+`"?$want`"?\s*$", 'IgnoreCase,Multiline'))) "stub args: $(([string]$calls).Trim())"
}

function Invoke-NcPulled {
    param([string]$Id, [double]$Dy)
    $rig = Start-NcRig ($Id -replace '\.', '-')
    $ov = $rig.Ov
    Check "$Id.pull" (Open-NcSlot $rig 'folderb' $Dy) "pull-press folderb, pull-move $Dy, pull-release taken"
    Check "$Id.click" (Send-LiveDrive $ov 'new-click folderb' -SettleMs 300) 'new-click folderb taken'
    $req = Wait-NcRequest $rig
    Test-NcRequest $Id $rig $req $rig.B
    if (-not $req) { return }
    Write-NcAnswer $rig $req.id 'taken'
    Wait-LiveMs $ov 1500
    $still = Get-NcWhat $rig $req.id
    Check "$Id.not-ended-on-taken" (-not (Wait-LiveLog -Path $rig.Cmd -Pattern 'opened new:\w+ \d+' -Timeout 500 -Overlay $ov)) "what=$($still.what), no opened line while taken"
    Write-NcAnswer $rig $req.id 'opened'
    $m = Wait-LiveLog -Path $rig.Cmd -Pattern 'opened (new:[0-9a-f]+) (\d+) ' -Timeout 12000 -Overlay $ov
    Check "$Id.ended" ([bool]($m -and $m.Groups[2].Value -eq '0')) "overlay-cmd: $(if ($m) { $m.Value } else { (Read-LiveFile $rig.Cmd).Trim() }) (the host logs this as 'open: new ended 0')"
    $w = Wait-LiveLog -Path $rig.Watcher -Pattern ('new \(chip\) ' + $req.id.Substring(0, 8) + ': -> (\S+)') -Timeout 3000 -Overlay $ov
    Check "$Id.watcher" ([bool]($w -and $w.Groups[1].Value -eq 'ok')) "watcher.log: $(if ($w) { $w.Value } else { 'no new (chip) line' })"
}

$sc = [ordered]@{}

$sc['new-chat.1'] = @{ What = 'Panel view, two folders: B pulled down 40, + clicked: a newchat request for B, the stub saw -n B, a window claim then opened ends 0'; Run = {
        Invoke-NcPulled 'new-chat.1' 40
    } }

$sc['new-chat.2'] = @{ What = 'the same pulled UP (-40) on B: the same request for B'; Run = {
        Invoke-NcPulled 'new-chat.2' -40
    } }

$sc['new-chat.3'] = @{ What = 'a short pull (10) springs back: new-click finds no open slot, no request, no stub call'; Run = {
        $id = 'new-chat.3'
        $rig = Start-NcRig 'new-chat-3'
        $ov = $rig.Ov
        Check "$id.pull" (Open-NcSlot $rig 'folderb' 10) 'short pull taken'
        Check "$id.click" (Send-LiveDrive $ov 'new-click folderb' -SettleMs 1500) 'new-click taken'
        $m = Wait-LiveLog -Path $ov.LogFile -Pattern 'ui drive: new-click: no open slot' -Timeout 3000 -Overlay $ov
        Check "$id.no-slot" ([bool]$m) "log: $(if ($m) { $m.Value } else { 'no such line in ' + $ov.LogFile })"
        Check "$id.no-request" (-not (Test-Path -LiteralPath $rig.Req)) 'no open-request'
        Check "$id.no-code" (-not (Test-Path -LiteralPath $rig.Calls)) 'the stub was not run'
    } }

$sc['new-chat.4'] = @{ What = 'no claim at all: after ~30 s the overlay writes given-up, ends 24'; Run = {
        $id = 'new-chat.4'
        $rig = Start-NcRig 'new-chat-4'
        $ov = $rig.Ov
        Check "$id.pull" (Open-NcSlot $rig 'folderb' 40) 'pull taken'
        Check "$id.click" (Send-LiveDrive $ov 'new-click folderb' -SettleMs 300) 'new-click taken'
        $req = Wait-NcRequest $rig
        Check "$id.request" ([bool]($req -and $req.kind -eq 'newchat')) 'request written'
        if (-not $req) { return }
        $t = [Diagnostics.Stopwatch]::StartNew()
        $m = Wait-LiveLog -Path $rig.Cmd -Pattern 'opened (new:[0-9a-f]+) (\d+) ' -Timeout 45000 -Overlay $ov
        Check "$id.ended-24" ([bool]($m -and $m.Groups[2].Value -eq '24')) "overlay-cmd: $(if ($m) { $m.Value } else { (Read-LiveFile $rig.Cmd).Trim() }) after $([int]($t.ElapsedMilliseconds / 1000)) s since the request (the host logs 'open: new ended 24')"
        Check "$id.waited" ($t.ElapsedMilliseconds -ge 25000) "ended after $([int]$t.ElapsedMilliseconds) ms, not before the 30 s wait"
        $ans = Get-NcWhat $rig $req.id
        Check "$id.given-up" ([bool]($ans -and $ans.by -eq 'overlay' -and $ans.what -eq 'given-up')) "answer: by=$($ans.by) what=$($ans.what)"
        $w = Wait-LiveLog -Path $rig.Watcher -Pattern ('new \(chip\) ' + $req.id.Substring(0, 8) + ': -> (\S+)') -Timeout 3000 -Overlay $ov
        Check "$id.watcher" ([bool]($w -and $w.Groups[1].Value -eq 'no-taker')) "watcher.log: $(if ($w) { $w.Value } else { 'no new (chip) line' })"
    } }

$sc['new-chat.5'] = @{ What = 'a window claims then answers failed: ends 27'; Run = {
        $id = 'new-chat.5'
        $rig = Start-NcRig 'new-chat-5'
        $ov = $rig.Ov
        Check "$id.pull" (Open-NcSlot $rig 'folderb' 40) 'pull taken'
        Check "$id.click" (Send-LiveDrive $ov 'new-click folderb' -SettleMs 300) 'new-click taken'
        $req = Wait-NcRequest $rig
        Check "$id.request" ([bool]($req -and $req.kind -eq 'newchat')) 'request written'
        if (-not $req) { return }
        Write-NcAnswer $rig $req.id 'taken'
        Wait-LiveMs $ov 1500
        Write-NcAnswer $rig $req.id 'failed'
        $m = Wait-LiveLog -Path $rig.Cmd -Pattern 'opened (new:[0-9a-f]+) (\d+) ' -Timeout 15000 -Overlay $ov
        Check "$id.ended-27" ([bool]($m -and $m.Groups[2].Value -eq '27')) "overlay-cmd: $(if ($m) { $m.Value } else { (Read-LiveFile $rig.Cmd).Trim() }) (the host logs 'open: new ended 27')"
        $w = Wait-LiveLog -Path $rig.Watcher -Pattern ('new \(chip\) ' + $req.id.Substring(0, 8) + ': -> (\S+)') -Timeout 3000 -Overlay $ov
        Check "$id.watcher" ([bool]($w -and $w.Groups[1].Value -eq 'no-tab')) "watcher.log: $(if ($w) { $w.Value } else { 'no new (chip) line' })"
    } }

$sc['new-chat.6'] = @{ What = 'a vertical drag on a chat row still moves the panel (drawn.pos changes) and writes no request'; Run = {
        $id = 'new-chat.6'
        $rig = Start-NcRig 'new-chat-6'
        $ov = $rig.Ov
        $key = $rig.Rows[0].key
        $before = @((Get-LiveUi $ov).drawn.pos[0])
        $ok = (Send-LiveDrive $ov "row-press $key" -SettleMs 300) -and (Send-LiveDrive $ov "row-move $key 0 40" -SettleMs 300) -and (Send-LiveDrive $ov 'row-release' -SettleMs 800)
        Check "$id.drive" $ok 'row-press, row-move 0 40, row-release taken'
        $u = Wait-LiveUi $ov { param($u) $u.drawn.pos[0][1] -ne $before[1] } -Timeout 3000
        $after = if ($u) { @($u.drawn.pos[0]) } else { @((Get-LiveUi $ov).drawn.pos[0]) }
        Check "$id.moved" ([bool]($u -and $after[1] -ne $before[1])) "panel pos $($before -join ',') -> $($after -join ',')"
        Check "$id.no-request" (-not (Test-Path -LiteralPath $rig.Req)) 'no open-request'
    } }

$code = 1
try {
    $script:NcExe = if ($List) { $null } else { Get-LiveOverlayExe -Exe $Exe }
    $code = Invoke-LiveScenarios -Script 'overlay-new-chat' -Scenarios $sc -Only $Only -List:$List
} finally {
    Stop-LiveAll
    if (-not $List -and -not $Keep) {
        $d = Join-Path (Get-LiveRoot) 'data\live\overlay-new-chat'
        if (Test-Path -LiteralPath $d) { try { Remove-LiveTree $d } catch { Write-Host "(left $d : $($_.Exception.Message))" } }
    }
}
exit $code
