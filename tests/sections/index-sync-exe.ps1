# tests/sections/index-sync-exe.ps1: dot-sourced by tests/run-tests.ps1 in its
# turn, never on its own - it uses what the runner and the sections before it set.

# --- the chat index's sync in the overlay's exe (--index-sync) -----------------
Section 'the chat index''s sync in the overlay''s exe'
if (-not $suiteOverlay) { Write-Host '  skip  index-sync-exe: no -Overlay <chatq-overlay.exe>, so the real exe is not run' -ForegroundColor Yellow; return }

# homes, an index and a root of this section's own, with Hangul and spaces in
# every path the exe is handed
$ixDir = Join-Path $sb (U 'index exe \uD55C\uAE00 home')
$ixClaude = Join-Path $ixDir 'claude home'
$ixCodex = Join-Path $ixDir (U 'codex \uD648')
$ixGemini = Join-Path $ixDir (U 'gemini \uD648')
$ixCopilot = Join-Path $ixDir (U 'copilot cli \uD648')
$ixData = Join-Path $ixDir 'data'
$null = New-Item -ItemType Directory -Path $ixData, $ixGemini, (Join-Path $ixClaude 'projects'), (Join-Path $ixCodex 'sessions\2026\09\21') -Force
# the providers the exe reads
$ixOurs = 'claude', 'codex', 'antigravity', 'gemini', 'copilotcli'

$null = New-FakeChat $projA 'd1d1d1d1-0000-4000-8000-000000000001' (U '\uD55C\uAE00 \uC81C\uBAA9') 2 @((U '\uCCAB \uC9C8\uBB38'), 'a second prompt') -HomeDir $ixClaude
$null = New-FakeChat $projM 'd1d1d1d1-0000-4000-8000-000000000002' 'Index exe mobile chat' 5 @('one prompt') -HomeDir $ixClaude
function New-IxRollout([string]$Id, $Cwd) {
    $meta = [ordered]@{ session_id = $Id; id = $Id; originator = 'codex_vscode' }
    if ($Cwd) { $meta['cwd'] = $Cwd }
    $at = (Get-Date).ToUniversalTime().AddHours(-3).ToString('o')
    $lines = (ConvertTo-NodeJson ([ordered]@{ timestamp = $at; type = 'session_meta'; payload = $meta })),
    (ConvertTo-NodeJson ([ordered]@{ timestamp = $at; type = 'response_item'; payload = [ordered]@{ type = 'message'; role = 'user'; content = @([ordered]@{ type = 'input_text'; text = "rollout $Id" }) } }))
    [System.IO.File]::WriteAllText((Join-Path $ixCodex "sessions\2026\09\21\rollout-2026-09-21T10-00-00-$Id.jsonl"), ($lines -join "`n") + "`n", $utf8)
}
New-IxRollout '01900000-0000-7000-8000-00000000d101' $projA
New-IxRollout '01900000-0000-7000-8000-00000000d102' $null
[System.IO.File]::WriteAllText((Join-Path $ixCodex 'session_index.jsonl'), (ConvertTo-NodeJson ([ordered]@{ id = '01900000-0000-7000-8000-00000000d101'; thread_name = (U '\uC2A4\uB808\uB4DC') })) + "`n", $utf8)
# gemini: one chat whose slug projects.json names, one with no folder. The file
# is older than both, else the one with none is read again on every sync
$ixProjects = Join-Path $ixGemini 'projects.json'
[System.IO.File]::WriteAllText($ixProjects, (Get-GmJson ([ordered]@{ projects = [ordered]@{ ($projA.ToLowerInvariant()) = 'proja' } })), $utf8)
(Get-Item -LiteralPath $ixProjects).LastWriteTime = (Get-Date).AddDays(-30)
$null = New-FakeGemini (Join-Path $ixGemini 'tmp\proja\chats') @(
    (Get-GmMeta 'e1e1e1e1-0000-4000-8000-000000000001')
    (Get-GmMsg 'm1' 1 'user' (U '\uC81C\uBBF8\uB2C8 \uC9C8\uBB38'))
    (Get-GmSet ([ordered]@{ summary = (U '\uC81C\uBBF8\uB2C8 \uC694\uC57D') }))
) 'session-2026-09-21T10-00-e1e1e1e1.jsonl'
$null = New-FakeGemini (Join-Path $ixGemini 'tmp\nowhere\chats') @(
    (Get-GmMeta 'e1e1e1e2-0000-4000-8000-000000000002')
    (Get-GmMsg 'm1' 1 'user' (U '\uD3F4\uB354 \uC5C6\uB294 \uC81C\uBBF8\uB2C8'))
) 'session-2026-09-21T11-00-e1e1e1e2.jsonl'
# copilot cli: one chat with a name and a folder, one with neither
function Set-IxYaml([string]$Id, [string[]]$Lines) {
    [System.IO.File]::WriteAllText((Join-Path $ixCopilot "session-state\$Id\workspace.yaml"), ($Lines -join "`n") + "`n", $utf8)
}
function New-IxCopilot([string]$Id, [string]$Prompt, [string[]]$Yaml) {
    $dir = Join-Path $ixCopilot "session-state\$Id"
    $null = New-Item -ItemType Directory -Path $dir -Force
    $at = (Get-Date).ToUniversalTime().AddHours(-3).ToString('o')
    $line = ConvertTo-NodeJson ([ordered]@{ type = 'user.message'; data = [ordered]@{ content = $Prompt }; timestamp = $at })
    [System.IO.File]::WriteAllText((Join-Path $dir 'events.jsonl'), "$line`n", $utf8)
    Set-IxYaml $Id $Yaml
}
$ixCoId = 'e2e2e2e2-0000-4000-8000-000000000001'
$ixCoYaml = "id: $ixCoId", "cwd: $projA", "name: $(U '\uCF54\uD30C\uC77C\uB7FF \uC774\uB984')", 'user_named: false'
New-IxCopilot $ixCoId (U '\uCF54\uD30C\uC77C\uB7FF \uC9C8\uBB38') $ixCoYaml
New-IxCopilot 'e2e2e2e2-0000-4000-8000-000000000002' (U '\uD3F4\uB354 \uC5C6\uB294 \uCF54\uD30C\uC77C\uB7FF') @('id: e2e2e2e2-0000-4000-8000-000000000002')
# antigravity: one chat in each store, no db; last_conversations.json names the
# folder of the CLI's
$ixAgyCli = Join-Path $ixGemini 'antigravity-cli'
$ixAgySide = Join-Path $ixGemini 'antigravity'
$ixAgId = 'e4e4e4e4-0000-4000-8000-000000000001'
$null = New-FakeAgy $ixAgId @((Get-AgUser 0 (U '\uD55C\uAE00 agy \uC9C8\uBB38') 0)) -Root $ixAgyCli
$null = New-FakeAgy 'e4e4e4e4-0000-4000-8000-000000000002' @((Get-AgUser 0 'a sidebar prompt' 1)) 1 -Root $ixAgySide
$null = New-Item -ItemType Directory -Path (Join-Path $ixAgyCli 'cache') -Force
[System.IO.File]::WriteAllText((Join-Path $ixAgyCli 'cache\last_conversations.json'), (ConvertTo-NodeJson ([ordered]@{ $projA = $ixAgId })), $utf8)

# the exe runs from a folder of its own, never where it was built
$ixExe = Join-Path $ixDir 'bin\chatq-overlay.exe'
$null = New-Item -ItemType Directory -Path (Split-Path $ixExe) -Force
Copy-Item -LiteralPath $suiteOverlay -Destination $ixExe
$ixCsv = Join-Path $ixData 'chat-index.csv'
function Invoke-Ix([string]$Format = '1', [string]$Ask = ($ixOurs -join ',')) {
    $out = @(& $ixExe --index-sync --format $Format --data $ixData --claude-home $ixClaude --codex-home $ixCodex --gemini-home $ixGemini --copilot-home $ixCopilot --provider $Ask | ForEach-Object { "$_" }) -join ''
    $code = $LASTEXITCODE
    [pscustomobject]@{ Code = $code; Out = $out; Json = $(try { $out | ConvertFrom-Json } catch { $null }) }
}
function Get-IxBytes { if (Test-Path -LiteralPath $ixCsv) { [Convert]::ToBase64String([System.IO.File]::ReadAllBytes($ixCsv)) } else { '' } }

$ixR = Invoke-Ix
$ixText = if (Test-Path -LiteralPath $ixCsv) { [System.IO.File]::ReadAllText($ixCsv, $utf8) } else { '' }
$ixHangul = @((U '\uD55C\uAE00 \uC81C\uBAA9'), (U '\uC2A4\uB808\uB4DC'), (U '\uC81C\uBBF8\uB2C8 \uC694\uC57D'), (U '\uCF54\uD30C\uC77C\uB7FF \uC774\uB984'))
Check 'the exe syncs two chats of each of its five providers, Hangul in paths and titles, into a file with a byte-order mark' (
    $ixR.Code -eq 0 -and $ixR.Json.rows -eq 10 -and -not @($ixHangul | Where-Object { -not $ixText.Contains($_) }) -and [System.IO.File]::ReadAllBytes($ixCsv)[0] -eq 0xEF) "exit $($ixR.Code) $($ixR.Out)"
$ixFile = Get-IxBytes
$ixR = Invoke-Ix
Check 'nothing changed: nothing read again and the file as it was' ($ixR.Code -eq 0 -and $ixR.Json.fresh -eq 0 -and $ixR.Json.wrote -eq $false -and (Get-IxBytes) -ceq $ixFile) "exit $($ixR.Code) $($ixR.Out)"
# the chat's own file stays as it was: workspace.yaml alone says so
$ixNewName = U '\uC0C8 \uC774\uB984'
Set-IxYaml $ixCoId ($ixCoYaml[0], $ixCoYaml[1], "name: $ixNewName", 'user_named: true')
$ixR = Invoke-Ix -Ask 'copilotcli'
Check 'a Copilot rename in workspace.yaml alone is seen' ($ixR.Code -eq 0 -and $ixR.Json.wrote -eq $true -and [System.IO.File]::ReadAllText($ixCsv, $utf8).Contains($ixNewName)) "exit $($ixR.Code) $($ixR.Out)"
$ixFile = Get-IxBytes
$ixR = Invoke-Ix -Format '99'
$ixN = Invoke-Ix -Ask 'claude,nope'
Check 'another row format, or a provider it does not read: exit 3 and nothing written' ($ixR.Code -eq 3 -and $ixN.Code -eq 3 -and (Get-IxBytes) -ceq $ixFile) "$($ixR.Out) $($ixN.Out)"
