# tests/vectors/checkpoint-hook.ps1: native/vectors/checkpoint-hook.json.
# The checkpoint's PostToolUse hook: the real Start-ChatqCheckpointHook
# (src/ask.ps1) and everything it calls, over input.gate, input.config,
# input.overlay (each a file's text, or null for no file) and the told markers
# of input.told ("<key>/<session>", or "<key>/" for an empty folder), at
# input.now, the zone Korea Standard Time, with CLAUDE_CONFIG_DIR
# input.configDir (null: unset). "{home}" in configDir and in a usage entry's
# home is $HOME here and a made-up one in Rust; in the overlay's text it is
# written JSON-escaped. Only the two ends of the hook are stubbed: its print
# (which throws when input.tellFails) and its log line. Read by
# native/crates/chatq-core/tests/checkpoint_hook_vectors.rs.
# -> {end, gate, out, log, told}

$script:NvCkNowText = '2026-10-15T03:00:00.000Z'
$script:NvCkNowMs = [int64]1792033200000
$script:NvCkSid = '11111111-2222-4333-8444-555555555555'

function Get-NvCkWindow([string]$Label, $Percent, $Ahead = 7200000, [string]$Limited = 'false') {
    $reset = if ($null -eq $Ahead) { '' } else { ',"resetsAt":' + ($script:NvCkNowMs + [int64]$Ahead) }
    return '{"label":"' + $Label + '","percent":' + $Percent + $reset + ',"limited":' + $Limited + '}'
}

function Get-NvCkEntry($Windows, [int]$AgeMin = 1, [string]$Provider = 'claude', $EntryHome = '{home}\\.claude', [string]$Stale = 'false') {
    $h = if ($null -eq $EntryHome) { '' } else { ',"home":"' + $EntryHome + '"' }
    $w = @($Windows)
    $list = if ($w.Count -eq 1 -and $w[0].StartsWith('!')) { $w[0].Substring(1) } else { '[' + ($w -join ',') + ']' }
    return '{"provider":"' + $Provider + '","stale":' + $Stale + ',"at":' + ($script:NvCkNowMs - $AgeMin * 60000) + $h + ',"windows":' + $list + '}'
}

function Get-NvCkUsage($Entries) { return '{"header":{"usage":[' + (@($Entries) -join ',') + ']}}' }

function Get-NvCkKey([string]$Label, $Ahead = 7200000) {
    $min = [int64][Math]::Round([double]($script:NvCkNowMs + [int64]$Ahead) / 600000, [MidpointRounding]::AwayFromZero) * 10
    return "$Label-$min"
}

function New-NvCkCase {
    param([string]$Name, $Overlay = 'armed', $Gate = '0 -', $Config = '{"usage":{"checkpoint":90}}',
        [string]$Session = $script:NvCkSid, [int]$Sub = 0, $ConfigDir = $null, [bool]$TellFails = $false, [string[]]$Told = @())
    if ($Overlay -ceq 'armed') { $Overlay = Get-NvCkUsage (Get-NvCkEntry @((Get-NvCkWindow '5h' 91), (Get-NvCkWindow 'week' 10 259200000))) }
    if ($null -ne $Gate) { $Gate = "$Gate`n" }
    return [ordered]@{ name = $Name; input = [ordered]@{ now = $script:NvCkNowText; session = $Session; sub = $Sub; configDir = $ConfigDir; tellFails = $TellFails
            gate = $Gate; config = $Config; overlay = $Overlay; told = @($Told) }
    }
}

Register-NvVector -Name 'checkpoint-hook' -About 'Start-ChatqCheckpointHook (src/ask.ps1) over input.gate, input.config, input.overlay and input.told at input.now, the zone Korea Standard Time, CLAUDE_CONFIG_DIR input.configDir: the word it returns, the gate it leaves, the line it prints, its log line and the told markers. -> {end, gate, out, log, told}. Rust: chatq_core::checkpointhook' -Cases {
    $now = [int64]($script:NvCkNowMs / 1000)
    $later = $now + 100
    $key = Get-NvCkKey '5h'
    $wk = Get-NvCkKey 'week' 259200000
    $one = { param($w) Get-NvCkUsage (Get-NvCkEntry $w) }
    $five = { param($p = 91, $ahead = 7200000, $limited = 'false', $label = '5h') Get-NvCkUsage (Get-NvCkEntry @(Get-NvCkWindow $label $p $ahead $limited)) }
    $armedAs = { param([int]$age = 1, $entryHome = '{home}\\.claude', $provider = 'claude', $stale = 'false') Get-NvCkUsage (Get-NvCkEntry @(Get-NvCkWindow '5h' 91) $age $provider $entryHome $stale) }

    New-NvCkCase 'told, the 5h window'
    New-NvCkCase 'told, the week higher' (& $one @((Get-NvCkWindow '5h' 91), (Get-NvCkWindow 'week' 95 259200000)))
    New-NvCkCase 'a tie goes to 5h' (& $one @((Get-NvCkWindow 'week' 93 259200000), (Get-NvCkWindow '5h' 93)))
    New-NvCkCase 'both under' (& $one @((Get-NvCkWindow '5h' 89), (Get-NvCkWindow 'week' 10 259200000)))
    New-NvCkCase 'one limited' (& $one @((Get-NvCkWindow '5h' 99 7200000 'true'), (Get-NvCkWindow 'week' 92 259200000)))
    New-NvCkCase 'both limited' (& $one @((Get-NvCkWindow '5h' 99 7200000 'true'), (Get-NvCkWindow 'week' 99 259200000 'true')))
    New-NvCkCase 'percent equal to the setting' (& $five 90)
    New-NvCkCase 'percent 91.9 says 91' (& $five 91.9)
    New-NvCkCase 'a reset past' (& $five 95 -60000)
    New-NvCkCase 'a reset exactly now' (& $five 95 0)
    New-NvCkCase 'no resetsAt' (& $five 95 $null)
    New-NvCkCase 'a reset on another day' (& $five 95 90000000)
    New-NvCkCase 'a reset 200 ms before a minute' (& $five 95 7259800)
    New-NvCkCase 'a reset 200 ms after that minute, the same key' (& $five 95 7260200)
    New-NvCkCase 'a label in capitals' (& $five 95 7200000 'false' '5H')
    New-NvCkCase 'a third label at 99' (& $one @((Get-NvCkWindow 'week opus' 99), (Get-NvCkWindow '5h' 10)))
    New-NvCkCase 'windows one object, not a list' (Get-NvCkUsage (Get-NvCkEntry ('!' + (Get-NvCkWindow '5h' 91))))
    New-NvCkCase 'a stale figure' (& $armedAs 1 '{home}\\.claude' 'claude' 'true')
    New-NvCkCase 'a figure 30 minutes old' (& $armedAs 30)
    New-NvCkCase 'a figure 31 minutes old' (& $armedAs 31)
    New-NvCkCase 'no Claude entry' (Get-NvCkUsage @())
    New-NvCkCase 'a Codex entry only' (& $armedAs 1 '{home}\\.codex' 'codex')
    New-NvCkCase 'another home, the default chat takes any entry' (& $armedAs 1 '{home}\\other')
    New-NvCkCase 'no home in the entry' (& $armedAs 1 $null)
    New-NvCkCase 'the default config dir named' (& $armedAs 1 '{home}\\other') -ConfigDir '{home}\.claude'
    New-NvCkCase 'the default config dir, a trailing slash and capitals' (& $armedAs 1 '{home}\\other') -ConfigDir '{home}\.CLAUDE\'
    New-NvCkCase 'another config dir, another entry''s home' -ConfigDir '{home}\.claude-work'
    New-NvCkCase 'another config dir, its own entry' (& $armedAs 1 '{home}\\.claude-work') -ConfigDir '{home}\.claude-work\'
    New-NvCkCase 'another config dir, no home in the entry' (& $armedAs 1 $null) -ConfigDir '{home}\.claude-work'
    foreach ($off in @(@('the setting absent', '{"usage":{}}'), @('the setting 49', '{"usage":{"checkpoint":49}}'), @('the setting 100', '{"usage":{"checkpoint":100}}'), @('the setting in text', '{"usage":{"checkpoint":"90"}}'))) {
        New-NvCkCase "$($off[0]): off, the gate gone, told kept" -Config $off[1] -Told "$key/$($script:NvCkSid)"
    }
    New-NvCkCase 'no config.json' -Config $null
    New-NvCkCase 'no overlay.json' $null
    New-NvCkCase 'a broken overlay.json' '{"header":{"usage":['
    New-NvCkCase 'no gate' -Gate $null
    New-NvCkCase 'an empty gate' -Gate ''
    New-NvCkCase 'a gate of one word' -Gate '0'
    New-NvCkCase 'a garbage gate' -Gate 'garbage'
    New-NvCkCase 'a garbage gate with a key' (& $five 10) -Gate 'garbage 5h-777'
    New-NvCkCase 'due, the key kept through the look' -Gate '0 5h-777'
    New-NvCkCase 'not due, no key: no look' -Gate "$later -"
    New-NvCkCase 'not due, the key the same' -Gate "$later $key"
    New-NvCkCase 'not due, the key changed' -Gate "$later 5h-777"
    New-NvCkCase 'not due, the key gone' (& $five 10) -Gate "$later 5h-777"
    New-NvCkCase 't equal to now is due' -Gate "$now -"
    New-NvCkCase 'a subagent while armed' -Sub 1
    New-NvCkCase 'a session that is no id' -Session 'not-an-id'
    New-NvCkCase 'a session in capitals' -Session 'ABCDEF11-2222-4333-8444-555555555555'
    New-NvCkCase 'told already' -Told "$key/$($script:NvCkSid)"
    New-NvCkCase 'another chat told' -Told "$key/21111111-2222-4333-8444-555555555555"
    New-NvCkCase 'told in the other window' (& $one @(Get-NvCkWindow 'week' 92 259200000)) -Told "$key/$($script:NvCkSid)"
    New-NvCkCase 'the print fails: no marker' -TellFails $true
    $min = [int64][Math]::Floor($now / 60)
    $kept = "5h-$($min - 23 * 60 - 50)"
    $gone = "week-$($min - 24 * 60 - 10)"
    New-NvCkCase 'the prune: 23 h 50 kept, 24 h 10 gone, a name with no number kept' -Told "$kept/$($script:NvCkSid)", "$gone/$($script:NvCkSid)", 'junk/'
    New-NvCkCase 'no prune when not due' -Gate "$later $key" -Told "$gone/$($script:NvCkSid)"
    New-NvCkCase 'the week told' (& $one @(Get-NvCkWindow 'week' 92 259200000)) -Told "$wk/21111111-2222-4333-8444-555555555555"
} -Expect {
    param($In, $Name)
    Use-NvTimeZone 'Korea Standard Time' {
        $null = Enter-NvData $Name
        $aside = $env:CLAUDE_CONFIG_DIR
        try {
            if ($null -eq $In.configDir) { Remove-Item env:CLAUDE_CONFIG_DIR -EA SilentlyContinue }
            else { $env:CLAUDE_CONFIG_DIR = ([string]$In.configDir).Replace('{home}', $HOME) }
            $gate = Join-Path $script:ChatqCheckpointDir 'gate'
            $told = Join-Path $script:ChatqCheckpointDir 'told'
            if ($null -ne $In.gate) { $null = New-Item -ItemType Directory -Path $script:ChatqCheckpointDir -Force; [IO.File]::WriteAllText($gate, [string]$In.gate, $script:NvUtf8) }
            if ($null -ne $In.config) { [IO.File]::WriteAllText($script:ChatqConfigPath, [string]$In.config, $script:NvUtf8) }
            if ($null -ne $In.overlay) { [IO.File]::WriteAllText($script:ChatOverlayPath, ([string]$In.overlay).Replace('{home}', $HOME.Replace('\', '\\')), $script:NvUtf8) }
            foreach ($m in @($In.told)) {
                if (-not $m) { continue }
                $k, $s = ([string]$m).Split('/')
                $null = New-Item -ItemType Directory -Path (Join-Path $told $k) -Force
                if ($s) { [IO.File]::WriteAllText((Join-Path (Join-Path $told $k) $s), '') }
            }
            $script:NvCkOut = $null
            $script:NvCkLog = $null
            $script:NvCkFails = [bool]$In.tellFails
            function Write-ChatqAskStdout { param([string]$Line) if ($script:NvCkFails) { throw 'print failed' }; $script:NvCkOut = $Line }
            function Write-ChatqAskLog { param([string]$Text) $script:NvCkLog = $Text }
            $word = Use-NvClock ([string]$In.now) { Start-ChatqCheckpointHook -Session ([string]$In.session) -Sub ([int]$In.sub) }
            $left = @(foreach ($d in @(Get-ChildItem -LiteralPath $told -Directory -EA SilentlyContinue)) {
                    $files = @(Get-ChildItem -LiteralPath $d.FullName -File)
                    if ($files.Count -eq 0) { "$($d.Name)/" } else { foreach ($f in $files) { "$($d.Name)/$($f.Name)" } }
                })
            $left = [string[]]$left
            [Array]::Sort($left, [StringComparer]::Ordinal)
            return [ordered]@{
                end = [string]$word
                gate = $(if (Test-Path -LiteralPath $gate) { [IO.File]::ReadAllText($gate) } else { $null })
                out = $script:NvCkOut
                log = $script:NvCkLog
                told = @($left)
            }
        }
        finally { [Environment]::SetEnvironmentVariable('CLAUDE_CONFIG_DIR', $aside) }
    }
}