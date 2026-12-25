<#
Tier 1 half of the per-day token sum's proof on this PC's real chats: the real
Get-ChatUsageHistory (src/chatrm.ps1) over the real Claude projects folder, 14
days, every project, by day and by project, as this edition (5.1 is 'desktop',
pwsh 7 is 'core') answers it. The Rust side is native/crates/chatq-core/tests/
usage_history_real.rs (real_claude_sum), which reads the files this writes.

    powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\real-usage-history.ps1 -Out <folder> -Now <ISO instant>
    pwsh       -NoProfile -File tests/live/real-usage-history.ps1 -Out <folder> -Now <ISO instant>

Read only on ~/.claude (CLAUDE_CONFIG_DIR where set): nothing is started, no
watcher, no overlay, no process. Only src/core.ps1 and src/chatrm.ps1 are
dot-sourced, which is all Get-ChatUsageHistory needs with -Root given. Writes to
-Out: ps-<desktop|core>-<day|project>.json, the rows as [{key, input, output,
cacheWrite, cacheRead, turns}] (an object {"error": text} where it throws), and
now.txt, the instant given. Prints the row counts and the seconds each took,
never a project name. The exit code is 1 where a call threw.
#>
param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$Now)
$ErrorActionPreference = 'Stop'
$inv = [System.Globalization.CultureInfo]::InvariantCulture
$utf8 = New-Object System.Text.UTF8Encoding $false
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$script:ChatRoot = $repo
. (Join-Path $repo 'src\core.ps1')
. (Join-Path $repo 'src\chatrm.ps1')

$nowAt = [datetime]::Parse($Now, $inv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
$edition = if ($PSVersionTable.PSEdition -eq 'Core') { 'core' } else { 'desktop' }
$root = Join-Path $script:ChatClaudeHome 'projects'
$null = New-Item -ItemType Directory -Path $Out -Force
[System.IO.File]::WriteAllText((Join-Path $Out 'now.txt'), $Now, $utf8)

$failed = 0
foreach ($by in $false, $true) {
    $name = "ps-$edition-$(if ($by) { 'project' } else { 'day' }).json"
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        $rows = @(Get-ChatUsageHistory -Days 14 -ByProject:$by -AllProjects -Root $root -Now $nowAt)
        $json = '[' + (($rows | ForEach-Object {
                    [ordered]@{ key = [string]$_.Key; input = [int64]$_.Input; output = [int64]$_.Output
                        cacheWrite = [int64]$_.CacheWrite; cacheRead = [int64]$_.CacheRead; turns = [int64]$_.Turns } |
                        ConvertTo-Json -Compress
                    }) -join ',') + ']'
        Write-Host "$name : $($rows.Count) rows, $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"
    }
    catch {
        $failed++
        $json = [ordered]@{ error = [string]$_.Exception.Message } | ConvertTo-Json -Compress
        Write-Host "$name : error after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"
    }
    [System.IO.File]::WriteAllText((Join-Path $Out $name), $json, $utf8)
}
exit $failed
