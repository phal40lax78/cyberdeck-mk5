# tests/vectors/overlay-usage-files.ps1: native/vectors/overlay-usage-files.json (native/SPEC.md 6.1).
# The files usage reads (native/overlay/collect/src/usage.rs): where
# .claude.json is (Get-ChatqClaudeJsonPath), its cache block
# (Read-ChatqClaudeUsageCache, src/overlay-data.ps1) and Codex's rollouts
# (Read-ChatqCodexUsage).
#
# A file is {path, text | lines, bom, mtime}: '@/x' in a path is <data>\x,
# lines are joined with LF and end with one, a line '@pad:N' is a record
# N characters of padding long, mtime is a UTC stamp. Korea Standard Time.
# Times in answers are UTC 'o'; a throw is {error: true}. The helpers here
# serve overlay-usage-select.ps1 too.

function Expand-NvOverlayUsagePath([string]$S, [string]$Data) {
    if ($S.StartsWith('@/')) { return $Data + '\' + ($S.Substring(2) -replace '/', '\') }
    return $S
}

function Get-NvOverlayUsageCache($Block) {
    # a .claude.json holding Claude Code's usage cache $Block among the rest
    return '{"userID":"u1","cachedUsageUtilization":' + (ConvertTo-NvJson $Block -Compress) + ',"projects":{"C:\\code":{}}}'
}

function Get-NvOverlayUsageRollout([string]$At, $Limits) {
    # a rollout's token_count record, rate_limits $Limits; no $At, no timestamp
    $rec = [ordered]@{}
    if ($At) { $rec['timestamp'] = $At }
    $rec['type'] = 'event_msg'
    $rec['payload'] = [ordered]@{ type = 'token_count'; info = $null; rate_limits = $Limits }
    return (ConvertTo-NvJson $rec -Compress)
}

function Get-NvOverlayUsageLimits([double]$P5, [double]$PWeek, [int64]$Reset = 1792476000) {
    # Codex's two windows, as its rollouts carry them
    return [ordered]@{
        primary = [ordered]@{ used_percent = $P5; window_minutes = 300; resets_at = $Reset }
        secondary = [ordered]@{ used_percent = $PWeek; window_minutes = 10080; resets_at = 1792800000 }
    }
}

function Write-NvOverlayUsageFiles($Files, [string]$Data) {
    foreach ($f in @($Files)) {
        if ($null -eq $f) { continue }
        $p = Expand-NvOverlayUsagePath ([string]$f.path) $Data
        $text = if ($f.PSObject.Properties['lines']) {
            -join @(foreach ($l in @($f.lines)) {
                    $s = [string]$l
                    if ($s.StartsWith('@pad:')) { $s = '{"type":"pad","p":"' + ('x' * [int]$s.Substring(5)) + '"}' }
                    $s + "`n"
                })
        }
        else { [string]$f.text }
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
        $bytes = (New-Object System.Text.UTF8Encoding $false).GetBytes($text)
        if ($f.PSObject.Properties['bom'] -and $f.bom) { $bytes = [byte[]](0xEF, 0xBB, 0xBF) + $bytes }
        [System.IO.File]::WriteAllBytes($p, $bytes)
        if ($f.PSObject.Properties['mtime'] -and $f.mtime) {
            $t = [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime()
            [System.IO.File]::SetLastWriteTimeUtc($p, $t)
        }
    }
}

function ConvertTo-NvOverlayUsageUtc($D) {
    if ($null -eq $D) { return $null }
    return ([datetime]$D).ToUniversalTime().ToString('o', $script:NvInv)
}

function ConvertTo-NvOverlayUsageFigure($F) {
    # a figure as the readers make it: its windows and when it is from
    if ($null -eq $F) { return $null }
    return [ordered]@{
        windows = @(foreach ($w in @($F.Windows)) {
                [ordered]@{ label = [string]$w.Label; percent = [double]$w.Percent; resetsAt = (ConvertTo-NvOverlayUsageUtc $w.ResetsAt); severity = [string]$w.Severity }
            })
        at = (ConvertTo-NvOverlayUsageUtc $F.At)
    }
}

Register-NvVector -Name 'overlay-usage-files' -About 'The files usage reads (native/overlay/collect/src/usage.rs), golden. path: Get-ChatqClaudeJsonPath of claudeHome, ~ standing for $HOME both ways. cache: Read-ChatqClaudeUsageCache of <data>\c\.claude.json written as text (bom: with a UTF-8 BOM; no text, no file), {windows: [{label, percent, resetsAt, severity}], at} or null. rollout: files written, then Read-ChatqCodexUsage of order, the rollouts newest first, the same answer. A file is {path, text | lines, bom, mtime}: @/x is <data>\x, lines end with LF each, @pad:N is a padding record N characters long, mtime a UTC stamp. Korea Standard Time; a stamp with no zone is UTC to 5.1 and the zone''s wall clock to pwsh 7. Times are UTC o; a throw is {error: true}.' -Cases {
    $p = { param($n, $h) [ordered]@{ name = "path: $n"; input = [ordered]@{ do = 'path'; claudeHome = $h } } }
    $c = { param($n, $t, $more) $in = [ordered]@{ do = 'cache'; text = $t }; if ($more) { foreach ($k in $more.Keys) { $in[$k] = $more[$k] } }; [ordered]@{ name = "cache: $n"; input = $in } }
    $r = { param($n, $files, $order) [ordered]@{ name = "rollout: $n"; input = [ordered]@{ do = 'rollout'; files = $files; order = $order } } }

    # --- where .claude.json is ----------------------------------------------
    & $p 'no home: beside the default one' ''
    & $p 'the default home' '~\.claude'
    & $p 'the default home with a slash after' '~\.claude\'
    & $p 'the default home in other case' '~\.CLAUDE'
    & $p 'the default home with a forward slash: read as another' '~/.claude'
    & $p 'a home of its own' 'C:\cfg'
    & $p 'a home of its own with a slash after' 'C:\cfg\'

    # --- Claude Code's cache --------------------------------------------------
    $ok = [ordered]@{
        utilization = [ordered]@{ limits = @(
                [ordered]@{ kind = 'session'; percent = 40; resets_at = '2026-10-20T05:59:59.855Z'; severity = 'normal' },
                [ordered]@{ kind = 'weekly_all'; percent = 12.4; resets_at = '2026-10-24T00:00:00Z' }
            ) }
        fetchedAtMs = 1792464780000
    }
    & $c 'no file' $null
    & $c 'the block among the rest' (Get-NvOverlayUsageCache $ok)
    & $c 'with a BOM' (Get-NvOverlayUsageCache $ok) ([ordered]@{ bom = $true })
    & $c 'written spaced' ("{`n  ""userID"": ""u1"",`n  ""cachedUsageUtilization"" : {`n    ""utilization"": {""five_hour"": {""utilization"": 61, ""resets_at"": ""2026-10-20T05:00:00Z""}},`n    ""fetchedAtMs"": 1792464780000`n  }`n}`n")
    & $c 'cut off inside the block' ((Get-NvOverlayUsageCache $ok).Substring(0, 120))
    & $c 'no block' '{"userID":"u1","projects":{}}'
    & $c 'fetched at 0' (Get-NvOverlayUsageCache ([ordered]@{ utilization = $ok.utilization; fetchedAtMs = 0 }))
    & $c 'fetched at as a string' (Get-NvOverlayUsageCache ([ordered]@{ utilization = $ok.utilization; fetchedAtMs = '1792464780000' }))
    & $c 'fetched at past the calendar' (Get-NvOverlayUsageCache ([ordered]@{ utilization = $ok.utilization; fetchedAtMs = 100000000000000000 }))
    & $c 'no window to show' (Get-NvOverlayUsageCache ([ordered]@{ utilization = [ordered]@{ limits = @([ordered]@{ kind = 'overage'; percent = 5 }) }; fetchedAtMs = 1792464780000 }))
    & $c 'a percent that will not cast' (Get-NvOverlayUsageCache ([ordered]@{ utilization = [ordered]@{ limits = @([ordered]@{ kind = 'session'; percent = 'lots' }) }; fetchedAtMs = 1792464780000 }))
    & $c 'a reset with no zone' (Get-NvOverlayUsageCache ([ordered]@{ utilization = [ordered]@{ limits = @([ordered]@{ kind = 'session'; percent = 7; resets_at = '2026-10-20T14:59:45' }) }; fetchedAtMs = 1792464780000 }))
    & $c 'not JSON inside' '{"cachedUsageUtilization":{"utilization":{"limits":[{"kind":"session","percent":tru}]},"fetchedAtMs":1}}'

    # --- Codex's rollouts -----------------------------------------------------
    $a = '@/codex/sessions/2026/10/20/rollout-a.jsonl'
    $b = '@/codex/sessions/2026/10/19/rollout-b.jsonl'
    $meta = '{"timestamp":"2026-10-20T01:00:00.000Z","type":"session_meta","payload":{"id":"t1"}}'
    & $r 'no snapshot' @([ordered]@{ path = $a; lines = @($meta); mtime = '2026-10-20T02:00:00Z' }) @($a)
    & $r 'the newest snapshot' @([ordered]@{ path = $a; lines = @($meta,
                (Get-NvOverlayUsageRollout '2026-10-20T01:10:00.000Z' (Get-NvOverlayUsageLimits 10 20)),
                (Get-NvOverlayUsageRollout '2026-10-20T01:20:00.000Z' (Get-NvOverlayUsageLimits 12.5 21))); mtime = '2026-10-20T02:00:00Z' }) @($a)
    & $r 'a last line half written' @([ordered]@{ path = $a; lines = @(
                (Get-NvOverlayUsageRollout '2026-10-20T01:10:00.000Z' (Get-NvOverlayUsageLimits 10 20)),
                ((Get-NvOverlayUsageRollout '2026-10-20T01:20:00.000Z' (Get-NvOverlayUsageLimits 12.5 21)).Substring(0, 100))); mtime = '2026-10-20T02:00:00Z' }) @($a)
    & $r 'no timestamp: as old as its file' @([ordered]@{ path = $a; lines = @((Get-NvOverlayUsageRollout '' (Get-NvOverlayUsageLimits 3 4))); mtime = '2026-10-20T02:30:00Z' }) @($a)
    & $r 'the newest rollout has none' @(
        [ordered]@{ path = $a; lines = @($meta); mtime = '2026-10-20T02:00:00Z' },
        [ordered]@{ path = $b; lines = @((Get-NvOverlayUsageRollout '2026-10-19T09:00:00.000Z' (Get-NvOverlayUsageLimits 50 60))); mtime = '2026-10-19T10:00:00Z' }) @($a, $b)
    & $r 'a snapshot with no window passed over' @([ordered]@{ path = $a; lines = @(
                (Get-NvOverlayUsageRollout '2026-10-20T01:10:00.000Z' (Get-NvOverlayUsageLimits 10 20)),
                (Get-NvOverlayUsageRollout '2026-10-20T01:20:00.000Z' ([ordered]@{ primary = $null; secondary = $null; plan_type = 'plus' }))); mtime = '2026-10-20T02:00:00Z' }) @($a)
    & $r 'past the tail' @([ordered]@{ path = $a; lines = @(
                (Get-NvOverlayUsageRollout '2026-10-20T01:10:00.000Z' (Get-NvOverlayUsageLimits 10 20)),
                '@pad:270000'); mtime = '2026-10-20T02:00:00Z' }) @($a)
    & $r 'just inside the tail' @([ordered]@{ path = $a; lines = @(
                (Get-NvOverlayUsageRollout '2026-10-20T01:10:00.000Z' (Get-NvOverlayUsageLimits 10 20)),
                '@pad:261800'); mtime = '2026-10-20T02:00:00Z' }) @($a)
    & $r 'a key written spaced' @([ordered]@{ path = $a; lines = @('{"timestamp":"2026-10-20T01:10:00.000Z","payload":{"rate_limits" : {"primary":{"used_percent":33,"window_minutes":43200}}}}'); mtime = '2026-10-20T02:00:00Z' }) @($a)
    & $r 'a length that will not cast' @([ordered]@{ path = $a; lines = @('{"timestamp":"2026-10-20T01:10:00.000Z","payload":{"rate_limits":{"primary":{"used_percent":33,"window_minutes":"long"}}}}'); mtime = '2026-10-20T02:00:00Z' }) @($a)
} -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    Use-NvCulture 'en-US' {
        Use-NvTimeZone 'Korea Standard Time' {
            Use-NvClock '2026-10-20T03:00:00Z' {
                switch ([string]$In.do) {
                    'path' {
                        $h = [string]$In.claudeHome
                        if ($h.StartsWith('~')) { $h = $HOME + $h.Substring(1) }
                        $got = Get-ChatqClaudeJsonPath $h
                        if ($got.StartsWith($HOME, [StringComparison]::Ordinal)) { $got = '~' + $got.Substring($HOME.Length) }
                        return $got
                    }
                    'cache' {
                        $f = Join-Path $data 'c\.claude.json'
                        if ($null -ne $In.text) {
                            $bom = $In.PSObject.Properties['bom'] -and $In.bom
                            Write-NvOverlayUsageFiles @([pscustomobject]@{ path = '@/c/.claude.json'; text = $In.text; bom = $bom }) $data
                        }
                        try { return (ConvertTo-NvOverlayUsageFigure (Read-ChatqClaudeUsageCache $f)) } catch { return [ordered]@{ error = $true } }
                    }
                    'rollout' {
                        Write-NvOverlayUsageFiles $In.files $data
                        $fs = @(foreach ($o in @($In.order)) { Get-Item -LiteralPath (Expand-NvOverlayUsagePath ([string]$o) $data) })
                        try { return (ConvertTo-NvOverlayUsageFigure (Read-ChatqCodexUsage $fs)) } catch { return [ordered]@{ error = $true } }
                    }
                }
                throw "no such do: $($In.do)"
            }
        }
    }
}
