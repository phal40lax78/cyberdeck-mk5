# tests/sections/reload-safety.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'reload while a chat works'
# every check here drives chatq-cli
if (-not $suiteCli) { Write-Host '  skip  reload while a chat works: runs chatq-cli - no -Cli <exe> given' -ForegroundColor Yellow }
else {
# A project of its own: every chat in projA was written to just now by the
# sections above, which is "active" on its own.
$projW = Join-Path $work 'projW'
$null = New-Item -ItemType Directory -Path $projW -Force
$idW1 = 'abababab-abab-4bab-8bab-abababababab'
$idW2 = 'cdcdcdcd-cdcd-4dcd-8dcd-cdcdcdcdcdcd'
$pW1 = New-FakeChat $projW $idW1 'Workflow host chat' 2 @('run the review workflow')
$null = New-FakeChat $projW $idW2 'Quiet neighbour chat' 3 @('nothing much')
$null = @(chatindex *> $null)
function Set-Live([string]$Status = 'idle', [double]$StartedMinutesAgo = 60) {
    $at = [DateTimeOffset]::UtcNow.AddMinutes(-$StartedMinutesAgo).ToUnixTimeMilliseconds()
    $env:FAKE_AGENTS = '[{"pid":1,"sessionId":"' + $idW1 + '","kind":"interactive","status":"' + $Status + '","startedAt":' + $at + '}]'
}

# the transcript written past the 60 s layer: what Claude says of the chat decides
(Get-Item -LiteralPath $pW1).LastWriteTime = (Get-Date).AddMinutes(-2)
# the request the window reads carries the verdict. chatrm writes it only
# while a VS Code window is up, so one is listed for the exe
Push-Location -LiteralPath $projW
$rqGone = 'd4d4d4d4-0000-4000-8000-0000000000d4'
$rqTake = {
    param([string]$Status)
    Set-CliChat 4301 $idW1 $Status ''
    $null = New-FakeChat $projW $rqGone 'Gone chat' 1 @('gone')
    chatrm $rqGone -Force -NoWait *> $null
    Clear-CliChat
    if (Test-Path -LiteralPath $script:ChatReloadPath) { [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json }
}
Set-CliCode @(4300)
Set-Live 'busy'
$rqBusy = & $rqTake 'busy'
Set-Live 'idle'
$rqIdle = & $rqTake 'idle'
Set-CliCode @()
Pop-Location
Remove-Item env:FAKE_AGENTS
Check 'the reload request says whether a chat was working' ($rqBusy.busy -eq $true -and $rqIdle.busy -eq $false -and $rqBusy.kind -eq 'deleted') "$($rqBusy.busy) $($rqIdle.busy)"
}
