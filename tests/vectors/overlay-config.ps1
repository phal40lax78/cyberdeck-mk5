# tests/vectors/overlay-config.ps1: native/vectors/overlay-config.json, the
# overlay's settings as the snapshot carries them: Get-ChatOverlayConfig
# (src/overlay-data.ps1) of data/config.json, with Get-ChatqAutoContinue and
# Get-ChatqAutoContinueCrash (src/queue.ps1) for the top level. The Rust
# side is native/overlay/collect/src/config.rs, run by
# native/overlay/collect/tests/config.rs.
#
# input.text is config.json as it is (null: no file), input.windows and
# input.mac the platform the defaults read. The answer is the object in its
# key order, a NaN as the string 'NaN', or null where a cast PowerShell
# refuses fails the function's one statement. The casts are the point:
# [int] rounds half to even and parses text, and the two editions parse
# text differently. Text past ASCII is a \u escape in the JSON.

function New-NvOverlayConfigCase {
    # one case: config.json's text, on Windows unless -Mac or -Linux
    param([string]$Name, $Text, [switch]$Mac, [switch]$Linux)
    $win = -not ($Mac -or $Linux)
    return [ordered]@{ name = $Name; input = [ordered]@{ text = $Text; windows = $win; mac = [bool]$Mac } }
}

function New-NvOverlayConfigOver {
    # a case whose config.json is an overlay block of $Inner's members
    param([string]$Name, [string]$Inner)
    return (New-NvOverlayConfigCase $Name ('{"overlay": {' + $Inner + '}}'))
}

Register-NvVector -Name 'overlay-config' -About 'Get-ChatOverlayConfig (src/overlay-data.ps1) of data/config.json: the overlay block defaulted, cast and clamped ([int] rounds half to even and parses text as each edition does), theme, usageView and panel lowercased to their words, autoContinue and autoContinueCrash from the top level (Get-ChatqAutoContinue, Get-ChatqAutoContinueCrash in src/queue.ps1), keys found case-blind, lists unrolled as a pipeline unrolls them. The answer is the object in its key order, a NaN as the string NaN, or null where a refused cast fails the function.' -Cases {
    # --- the file and the platform -------------------------------------------
    New-NvOverlayConfigCase 'no config.json' $null
    New-NvOverlayConfigCase 'an empty object' '{}'
    New-NvOverlayConfigCase 'an empty object on a Mac' '{}' -Mac
    New-NvOverlayConfigCase 'an empty object on Linux' '{}' -Linux
    New-NvOverlayConfigCase 'not JSON' '{"overlay": {"width": 500'
    New-NvOverlayConfigCase 'null' 'null'
    New-NvOverlayConfigCase 'a comment and a trailing comma' ('{' + "`n" + '  // mine' + "`n" + '  "overlay": {"width": 500,},' + "`n" + '}')
    New-NvOverlayConfigCase 'a list of one config' '[{"overlay": {"width": 500}, "autoContinue": "on"}]'
    New-NvOverlayConfigCase 'a list of two configs' '[{"overlay": {"width": 500}}, {}]'
    New-NvOverlayConfigCase 'OVERLAY and its keys in capitals' '{"OVERLAY": {"WIDTH": 500, "THEME": "Light", "PANEL": "PS"}, "AUTOCONTINUE": "ON"}'
    foreach ($v in @('5', '"x"', 'true', '0', 'false', '""', '[]', '[null]')) {
        New-NvOverlayConfigCase "the whole file $v" $v
    }
    New-NvOverlayConfigCase 'an empty file' ''
    New-NvOverlayConfigCase 'a file of white space' " `r`n`t "
    New-NvOverlayConfigCase 'a byte-order mark first' ((U '\ufeff') + '{"overlay": {"width": 500}, "autoContinue": "on"}')

    # --- the overlay block itself ---------------------------------------------
    New-NvOverlayConfigCase 'overlay null' '{"overlay": null}'
    New-NvOverlayConfigCase 'overlay a string' '{"overlay": "big"}'
    New-NvOverlayConfigCase 'overlay a number' '{"overlay": 5}'
    New-NvOverlayConfigCase 'overlay false' '{"overlay": false}'
    New-NvOverlayConfigCase 'overlay an empty list' '{"overlay": []}'
    New-NvOverlayConfigCase 'overlay a list of one' '{"overlay": [{"width": 500, "recent": 2}]}'
    New-NvOverlayConfigCase 'overlay a list of two' '{"overlay": [{"width": 500}, {"width": 600}]}'
    New-NvOverlayConfigCase 'every field set' '{"overlay": {"width": 420, "maxRows": 12, "opacity": 0.8, "theme": "light", "prompts": false, "chipDelayMs": 250, "hotkey": "Ctrl+Alt+K", "consoleHotkey": "Ctrl+Alt+J", "nextHotkey": "Ctrl+Alt+N", "autoStart": false, "liveUsage": false, "usageSeconds": 120, "usageView": "bars", "copilotUsage": false, "codexUsage": false, "antigravityUsage": false, "cutOff": false, "recent": 9, "memoryWarn": 80, "leakGB": 4.5, "restartMB": 500, "panel": "ps"}, "autoContinue": "on", "autoContinueCrash": true}'

    # --- [int] and the clamps --------------------------------------------------
    New-NvOverlayConfigOver 'width below its floor' '"width": 100'
    New-NvOverlayConfigOver 'width past its ceiling' '"width": 5000'
    New-NvOverlayConfigOver 'width at its floor and maxRows at its ceiling' '"width": 260, "maxRows": 30'
    New-NvOverlayConfigOver 'width 380.5 rounds to even' '"width": 380.5, "maxRows": 7.5, "recent": 2.5'
    New-NvOverlayConfigOver 'width 381.5 rounds to even' '"width": 381.5, "maxRows": 0.5, "recent": -0.5'
    New-NvOverlayConfigOver 'width 400.4999' '"width": 400.4999, "chipDelayMs": 1e3'
    New-NvOverlayConfigOver 'maxRows 0 and 31' '"maxRows": 0, "recent": 21'
    New-NvOverlayConfigOver 'hudSize below its floor' '"hudSize": 49'
    New-NvOverlayConfigOver 'hudSize past its ceiling' '"hudSize": 999'
    New-NvOverlayConfigOver 'hudSize 100.5 rounds to even' '"hudSize": 100.5'
    New-NvOverlayConfigOver 'characterSize below its floor and past its ceiling' '"characterSize": 49, "hudSize": 999'
    New-NvOverlayConfigOver 'characterSize 100.5 rounds to even' '"characterSize": 100.5'
    New-NvOverlayConfigOver 'recent -1 and memoryWarn 100' '"recent": -1, "memoryWarn": 100, "restartMB": 5000'
    New-NvOverlayConfigOver 'zeros' '"recent": 0, "memoryWarn": 0, "restartMB": 0, "leakGB": 0'
    New-NvOverlayConfigOver 'askAutoSeconds 90' '"askAutoSeconds": 90'
    New-NvOverlayConfigOver 'askAutoSeconds past its ceiling' '"askAutoSeconds": 5000'
    New-NvOverlayConfigOver 'askAutoSeconds below its floor' '"askAutoSeconds": -5'
    New-NvOverlayConfigOver 'width as text' '"width": "500"'
    New-NvOverlayConfigOver 'width as padded text' '"width": " 500 "'
    New-NvOverlayConfigOver 'width as text with a point' '"width": "500.5"'
    New-NvOverlayConfigOver 'width as text with an exponent' '"width": "5e2"'
    New-NvOverlayConfigOver 'width as text with commas' '"width": "1,000"'
    New-NvOverlayConfigOver 'width as hex text' '"width": "0x200"'
    New-NvOverlayConfigOver 'width as # hex text' '"width": "#200"'
    New-NvOverlayConfigOver 'width as signed hex text' '"width": "-0x200"'
    New-NvOverlayConfigOver 'width as 1kb' '"width": "1kb"'
    New-NvOverlayConfigOver 'width as 0.5kb' '"width": "0.5kb"'
    New-NvOverlayConfigOver 'width as 400l' '"width": "400l"'
    New-NvOverlayConfigOver 'width as binary text' '"width": "0b111110100"'
    New-NvOverlayConfigOver 'width as 0x alone' '"width": "0x"'
    New-NvOverlayConfigOver 'fractions with an integer suffix' '"width": "400.5l", "maxRows": "1e1l", "recent": "2.5u"'
    New-NvOverlayConfigOver 'fractions with a suffix and a multiplier' '"width": "0.3lkb", "chipDelayMs": "0.5lkb"'
    New-NvOverlayConfigOver 'width as -1.5u' '"width": "-1.5u"'
    New-NvOverlayConfigOver 'width as hex with an l' '"width": "0xFFFFFFFFl"'
    New-NvOverlayConfigOver 'opacity as hex with an l' '"opacity": "0xFFFFFFFFl", "leakGB": "0x3Fl"'
    New-NvOverlayConfigOver 'hex filling a y or an s' '"maxRows": "0x0Fy", "recent": "0xFFy", "memoryWarn": "0x0050s"'
    New-NvOverlayConfigOver 'hex past a y' '"maxRows": "0x0FFy"'
    New-NvOverlayConfigOver 'binary filling 8 or 16 digits' '"memoryWarn": "0b11111111", "restartMB": "0b0000111111111111", "recent": "0b11111111s"'
    New-NvOverlayConfigOver 'leakGB as hex past 64 bits' '"leakGB": "0x0FFFFFFFFFFFFFFFF"'
    New-NvOverlayConfigOver 'width as empty text' '"width": ""'
    New-NvOverlayConfigOver 'width as blank text' '"width": "   "'
    New-NvOverlayConfigOver 'width after a no-break space' '"width": "\u00a0500"'
    New-NvOverlayConfigOver 'width with a point after a no-break space' '"width": "\u00a0500.5"'
    New-NvOverlayConfigOver 'width before an em space' '"width": "500\u2003"'
    New-NvOverlayConfigOver 'width as a word' '"width": "wide"'
    New-NvOverlayConfigOver 'width as Infinity' '"width": "Infinity"'
    New-NvOverlayConfigOver 'width true' '"width": true'
    New-NvOverlayConfigOver 'maxRows false' '"maxRows": false'
    New-NvOverlayConfigOver 'width an empty list' '"width": []'
    New-NvOverlayConfigOver 'width a list of one' '"width": [500]'
    New-NvOverlayConfigOver 'width a list of one list' '"width": [[500]]'
    New-NvOverlayConfigOver 'width a list of two' '"width": [500, 600]'
    New-NvOverlayConfigOver 'width an object' '"width": {"px": 500}'
    New-NvOverlayConfigOver 'width past Int32' '"width": 3000000000'
    New-NvOverlayConfigOver 'width as text past Int32' '"width": "2147483648"'
    New-NvOverlayConfigOver 'width 1e999 bare' '"width": 1e999'
    New-NvOverlayConfigOver 'width 1e999 as text' '"width": "1e999"'
    New-NvOverlayConfigOver 'width null is the default' '"width": null, "maxRows": null'

    # --- [double] ---------------------------------------------------------------
    New-NvOverlayConfigOver 'opacity below its floor' '"opacity": 0.1, "leakGB": -1'
    New-NvOverlayConfigOver 'opacity past its ceiling' '"opacity": 2, "leakGB": 100'
    New-NvOverlayConfigOver 'opacity as text' '"opacity": "0.5", "leakGB": "1.25"'
    New-NvOverlayConfigOver 'opacity as text with commas' '"opacity": "0,5"'
    New-NvOverlayConfigOver 'opacity true' '"opacity": true, "leakGB": false'
    New-NvOverlayConfigOver 'opacity NaN' '"opacity": "NaN", "leakGB": "NaN"'
    New-NvOverlayConfigOver 'opacity nan in lower case' '"opacity": "nan"'
    New-NvOverlayConfigOver 'opacity Infinity' '"opacity": "Infinity", "leakGB": "-Infinity"'
    New-NvOverlayConfigOver 'leakGB 1e400 as text' '"leakGB": "1e400"'
    New-NvOverlayConfigOver 'leakGB 1e999 bare' '"leakGB": 1e999, "opacity": -1e999'
    New-NvOverlayConfigOver 'leakGB as hex text' '"leakGB": "0x10"'
    New-NvOverlayConfigOver 'leakGB as 1kb' '"leakGB": "1kb"'
    New-NvOverlayConfigOver 'opacity a word' '"opacity": "half"'
    New-NvOverlayConfigOver 'opacity an empty list' '"opacity": []'
    New-NvOverlayConfigOver 'opacity after a no-break space' '"opacity": "\u00a00.5"'
    New-NvOverlayConfigOver 'opacity a list of one' '"opacity": [0.5]'
    New-NvOverlayConfigOver 'opacity an object' '"opacity": {}'

    # --- the words ---------------------------------------------------------------
    New-NvOverlayConfigOver 'theme absent is vscode' '"width": 400'
    New-NvOverlayConfigOver 'theme null is vscode' '"theme": null'
    New-NvOverlayConfigOver 'theme empty text' '"theme": ""'
    New-NvOverlayConfigOver 'theme in capitals' '"theme": "LIGHT", "usageView": "Bars", "panel": "Native"'
    New-NvOverlayConfigOver 'theme system' '"theme": "System"'
    New-NvOverlayConfigOver 'theme vscode' '"theme": "vscode"'
    New-NvOverlayConfigOver 'theme VSCode in capitals' '"theme": "VSCode"'
    New-NvOverlayConfigOver 'theme unknown' '"theme": "blue", "usageView": "graph", "panel": "wpf"'
    New-NvOverlayConfigOver 'theme with a space' '"theme": " light", "usageView": "bars "'
    New-NvOverlayConfigOver 'theme a number' '"theme": 5, "usageView": true, "panel": 1'
    New-NvOverlayConfigOver 'theme with a Kelvin sign' '"theme": "DAR\u212a"'
    New-NvOverlayConfigOver 'theme with a dotted capital I' '"theme": "L\u0130GHT"'
    New-NvOverlayConfigOver 'theme with a long s' '"theme": "\u017fystem"'
    New-NvOverlayConfigOver 'theme a list of one' '"theme": ["light"], "panel": ["ps"]'
    New-NvOverlayConfigOver 'theme a list of two' '"theme": ["light", "dark"]'
    New-NvOverlayConfigOver 'theme an empty list' '"theme": []'
    New-NvOverlayConfigOver 'animations off' '"animations": "off"'
    New-NvOverlayConfigOver 'animations windows in capitals' '"animations": "Windows"'
    New-NvOverlayConfigOver 'animations unknown' '"animations": "slow"'
    New-NvOverlayConfigOver 'animations a bool' '"animations": false'
    New-NvOverlayConfigOver 'animations an empty list' '"animations": []'
    New-NvOverlayConfigOver 'panelLines on' '"panelLines": "on"'
    New-NvOverlayConfigOver 'panelLines in capitals' '"panelLines": "ON"'
    New-NvOverlayConfigOver 'panelLines unknown' '"panelLines": "yes"'
    New-NvOverlayConfigOver 'panelLines a bool' '"panelLines": true'
    New-NvOverlayConfigOver 'usageView an empty list' '"usageView": []'
    New-NvOverlayConfigOver 'panel an empty list' '"panel": []'
    New-NvOverlayConfigOver 'panel empty' '"panel": ""'
    New-NvOverlayConfigOver 'panel null' '"panel": null'
    New-NvOverlayConfigOver 'panel native by name' '"panel": "native"'
    New-NvOverlayConfigOver 'host shadow' '"host": "shadow"'
    New-NvOverlayConfigOver 'host in capitals' '"host": "SHADOW"'
    New-NvOverlayConfigOver 'host ps by name' '"host": "ps"'
    New-NvOverlayConfigOver 'host rust' '"host": "rust"'
    New-NvOverlayConfigOver 'host rust in capitals' '"host": "RUST"'
    New-NvOverlayConfigOver 'host unknown' '"host": "wpf"'
    New-NvOverlayConfigOver 'host true' '"host": true'
    New-NvOverlayConfigOver 'host an empty list' '"host": []'

    # --- [bool] and [string] -------------------------------------------------------
    New-NvOverlayConfigOver 'prompts as the text false' '"prompts": "false", "cutOff": "0"'
    New-NvOverlayConfigOver 'prompts 0 and 1' '"prompts": 0, "cutOff": 1, "codexUsage": 0.0'
    New-NvOverlayConfigOver 'antigravityUsage off' '"antigravityUsage": false'
    New-NvOverlayConfigOver 'antigravityUsage as the text false' '"antigravityUsage": "false"'
    New-NvOverlayConfigOver 'antigravityUsage 0' '"antigravityUsage": 0'
    New-NvOverlayConfigOver 'antigravityUsage a list of zeros' '"antigravityUsage": [0, 0]'
    New-NvOverlayConfigOver 'antigravityUsage null is the default' '"antigravityUsage": null'
    New-NvOverlayConfigOver 'antigravityUsage in capitals' '"ANTIGRAVITYUSAGE": false'
    New-NvOverlayConfigOver 'prompts empty text' '"prompts": "", "cutOff": {}'
    New-NvOverlayConfigOver 'prompts lists' '"prompts": [], "cutOff": [false], "codexUsage": [0, 0], "copilotUsage": [[]]'
    New-NvOverlayConfigOver 'prompts null is the default' '"prompts": null, "autoStart": null, "liveUsage": null'
    New-NvOverlayConfigCase 'autoStart null on Linux' '{"overlay": {"autoStart": null, "liveUsage": null}}' -Linux
    New-NvOverlayConfigCase 'host unknown on a Mac' '{"overlay":{"host":"wpf"}}' -Mac
    New-NvOverlayConfigCase 'liveUsage on a Mac' '{"overlay": {"liveUsage": true}}' -Mac
    New-NvOverlayConfigOver 'hotkey a number' '"hotkey": 5, "consoleHotkey": 1.5, "nextHotkey": 2'
    New-NvOverlayConfigOver 'hotkey true' '"hotkey": true, "consoleHotkey": false, "nextHotkey": true'
    New-NvOverlayConfigOver 'hotkey a list' '"hotkey": ["Ctrl", "K"], "consoleHotkey": [], "nextHotkey": []'
    New-NvOverlayConfigOver 'hotkey an object' '"hotkey": {"key": "K", "mods": 3}'
    New-NvOverlayConfigOver 'hotkey empty' '"hotkey": "", "consoleHotkey": " x ", "nextHotkey": "none"'

    # --- usageAt: usage.at as the usage heads-ups read it (Get-ChatqUsageAlertConfig) ---
    foreach ($v in @('[75, 90]', '[90, 75, 75]', '"75, 90"', '" 60 ,80, 95 "', '60', '"60"', '[60, "80, 95"]', '[]', 'null', '""', '"x"', '[1, 2, 3, 4]', '0', '100', '[0]', '75.5', '"075"', '"1e1"', 'true', '{}', '[[75]]', '["75", " "]')) {
        New-NvOverlayConfigCase "usage.at $v" ('{"usage": {"at": ' + $v + '}}')
    }
    New-NvOverlayConfigCase 'usage.at in other case' '{"USAGE": {"AT": [60, 90]}}'
    New-NvOverlayConfigCase 'usage a string' '{"usage": "x"}'
    New-NvOverlayConfigCase 'usage null' '{"usage": null}'
    New-NvOverlayConfigCase 'usage a list of one' '{"usage": [{"at": 60}]}'
    New-NvOverlayConfigCase 'usage.at in a list of one config' '[{"usage": {"at": [60, 90]}}]'
    New-NvOverlayConfigCase 'usage.at inside overlay is not read' '{"overlay": {"usage": {"at": 60}}}'

    # --- autoContinue and autoContinueCrash -----------------------------------------
    foreach ($v in @('true', 'false', '"on"', '" ON "', '"off"', '"False"', '"ask"', '"yes"', '1', '0', 'null', '[]', '["on"]', '[true]', '[false]', '["on", "x"]', '{}', '"\u00a0on\u3000"')) {
        New-NvOverlayConfigCase "autoContinue $v" ('{"autoContinue": ' + $v + '}')
    }
    foreach ($v in @('true', 'false', '"on"', '" TRUE "', '"yes"', '"off"', '1', 'null', '[true]', '[]', '["true", "x"]', '"True"')) {
        New-NvOverlayConfigCase "autoContinueCrash $v" ('{"autoContinueCrash": ' + $v + '}')
    }
    New-NvOverlayConfigCase 'autoContinue inside overlay is not read' '{"overlay": {"autoContinue": "on", "autoContinueCrash": true}}'
    New-NvOverlayConfigCase 'AutoContinue in other case' '{"AutoContinue": "off", "AUTOCONTINUECRASH": "on"}'
    New-NvOverlayConfigCase 'autoContinue in a list of two configs' '[{"autoContinue": "on"}, {}]'
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    if ($null -ne $In.text) {
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $script:ChatqConfigPath) -Force
        [System.IO.File]::WriteAllText($script:ChatqConfigPath, [string]$In.text, (New-Object System.Text.UTF8Encoding $false))
    }
    $ocWin = $script:ChatqIsWindows
    $ocMac = $script:ChatIsMac
    try {
        $script:ChatqIsWindows = [bool]$In.windows
        $script:ChatIsMac = [bool]$In.mac
        $oc = try { Get-ChatOverlayConfig 2>$null } catch { $null }
    }
    finally {
        $script:ChatqIsWindows = $ocWin
        $script:ChatIsMac = $ocMac
    }
    if ($null -eq $oc) { return $null }
    $ocOut = [ordered]@{}
    foreach ($p in $oc.PSObject.Properties) {
        # assigned, not the value of an if: that would unroll usageAt's list of one
        $ocOut[$p.Name] = $p.Value
        if ($p.Value -is [double] -and [double]::IsNaN($p.Value)) { $ocOut[$p.Name] = 'NaN' }
    }
    return $ocOut
}
