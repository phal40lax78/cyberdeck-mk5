# tests/vectors/overlay-usage-fetch.ps1: native/vectors/overlay-usage-fetch.json (native/SPEC.md 6.1).
# Usage's fetch (native/overlay/collect/src/usage_fetch/): what each provider's
# raw reply becomes in the answer the host takes in, PowerShell's own fetch
# reading the same reply. The network, gh and codex app-server are never
# asked: a reply is handed over as recorded.
#   claude   Complete-ChatqUsageFetch over a recorded HTTP reply (status,
#            Retry-After header, body)
#   token    Get-ChatqClaudeToken over a .credentials.json's text
#   keychain Get-ChatqClaudeToken on a Mac with no .credentials.json, over a
#            security that is a function printing recorded text and exiting
#            with a recorded code; the real Keychain is never read
#   copilot  Complete-ChatqCopilotFetch over a gh that is a .cmd printing
#            recorded text and exiting with a recorded code (CHATQ_GH)
#   codex    Complete-ChatqCodexUsageFetch over a recorded app-server session
#            (its why, the reply's result, its error)
#   antigravity  Complete-ChatqAgyUsageFetch over an agy that is a .cmd
#            printing recorded text and exiting with a recorded code
#            (CHATQ_ANTIGRAVITY); a null exit is no agy at all
# each answer in the shape the usage step sent, which the host reads back:
#   claude  {ok, status, windows, why, retryAfter, auth}
#   copilot {ok, windows, why, quiet}
#   codex   {ok, windows, planType, why, quiet}
#   antigravity {ok, windows, why, quiet}
# a window {label, percent, resetsAt (UTC 'o'), severity}. Korea Standard Time.

function Get-NvOverlayUsageFetchWindows($W) {
    # the step's windows: ConvertTo-ChatOverlayStepTime for a reset
    return @(foreach ($w in @($W)) {
            if (-not $w) { continue }
            [ordered]@{ label = [string]$w.Label; percent = [double]$w.Percent; resetsAt = (ConvertTo-ChatOverlayStepTime $w.ResetsAt); severity = [string](Get-ChatField $w 'Severity') }
        })
}

function Get-NvOverlayUsageFetchWhy($D) { if ($D.Why) { [string]$D.Why } else { $null } }

function Read-NvOverlayUsageFetchValue($V) {
    # $V as the tool's ConvertFrom-Json reads it
    return ('{"v":' + (ConvertTo-NvJson $V -Compress) + '}' | ConvertFrom-Json).v
}

Register-NvVector -Name 'overlay-usage-fetch' -About 'Usage''s fetch (native/overlay/collect/src/usage_fetch/), golden: a provider''s recorded raw reply as PowerShell''s own fetch reads it, in the answer the host takes in. claude: {status, retryAfter (the header''s text), body} through Complete-ChatqUsageFetch, {ok, status, windows, why, retryAfter, auth}; token: {raw} a .credentials.json''s text (null: no file) through Get-ChatqClaudeToken, {token, why, auth}; keychain: {raw, exit} what a Mac''s security printed and its exit code, through Get-ChatqClaudeToken with no file, {token, why, auth}; copilot: {exit, out, err} through Complete-ChatqCopilotFetch with a gh that prints them, {ok, windows, why, quiet}; codex: {why, result, error} a codex app-server session''s end through Complete-ChatqCodexUsageFetch, {ok, windows, planType, why, quiet}; antigravity: {exit (null: no agy), out, err} through Complete-ChatqAgyUsageFetch with an agy that prints them, {ok, windows, why, quiet}, the why a fixed word that never holds agy''s text. A window is {label, percent, resetsAt, severity}, a reset UTC o. Korea Standard Time; a stamp with no zone is UTC to 5.1 and the zone''s wall clock to pwsh 7. The network, gh, codex, agy and the Keychain are never asked: only the reading of the reply is pinned.' -Cases {
    $c = { param($n, $status, $retry, $body) [ordered]@{ name = "claude: $n"; input = [ordered]@{ do = 'claude'; status = $status; retryAfter = $retry; body = $body } } }
    $t = { param($n, $raw) [ordered]@{ name = "token: $n"; input = [ordered]@{ do = 'token'; raw = $raw } } }
    $k = { param($n, $raw, $exit) [ordered]@{ name = "keychain: $n"; input = [ordered]@{ do = 'keychain'; raw = $raw; exit = $exit } } }
    $g = { param($n, $exit, $out, $err) [ordered]@{ name = "copilot: $n"; input = [ordered]@{ do = 'copilot'; exit = $exit; out = $out; err = $err } } }
    $x = { param($n, $why, $result, $err) [ordered]@{ name = "codex: $n"; input = [ordered]@{ do = 'codex'; why = $why; result = $result; error = $err } } }
    $a = { param($n, $exit, $out, $err) [ordered]@{ name = "antigravity: $n"; input = [ordered]@{ do = 'antigravity'; exit = $exit; out = $out; err = $err } } }

    # --- Claude's endpoint ----------------------------------------------------
    & $c 'limits: labels, a server colour, a reset to the minute' 200 $null '{"limits":[{"kind":"session","percent":42.5,"resets_at":"2026-10-20T07:59:59.855Z","severity":"warning"},{"kind":"weekly_all","percent":12,"resets_at":"2026-10-24T00:00:00Z"},{"kind":"weekly_scoped","percent":3,"scope":{"model":{"display_name":"Opus"}}},{"kind":"overage","percent":50}]}'
    & $c 'the older fields' 200 $null '{"five_hour":{"utilization":30,"resets_at":"2026-10-20T05:59:59.855Z"},"seven_day":{"utilization":8.5,"resets_at":"2026-10-24T00:00:00Z"}}'
    & $c 'a 200 with no window' 200 $null '{"limits":[{"kind":"overage","percent":50}]}'
    & $c 'a 200 that is no JSON' 200 $null 'not json at all'
    & $c 'a 200 with an empty object' 200 $null '{}'
    & $c '429 with Retry-After seconds' 429 '90' ''
    & $c '429 without Retry-After' 429 $null ''
    & $c '429 with Retry-After 0' 429 '0' ''
    & $c '429 with a Retry-After date long past' 429 'Wed, 21 Oct 2015 07:28:00 GMT' ''
    & $c '401 is the login' 401 $null '{"error":"unauthorized"}'
    & $c '403 is the login' 403 $null ''
    & $c '500 is a backoff' 500 $null 'oops'
    & $c '503 with Retry-After' 503 '30' ''

    # --- the saved login's token ----------------------------------------------
    & $t 'a good one' '{"claudeAiOauth":{"accessToken":"tok-1","expiresAt":4102444800000}}'
    & $t 'no expiry' '{"claudeAiOauth":{"accessToken":"tok-2"}}'
    & $t 'expired' '{"claudeAiOauth":{"accessToken":"tok-3","expiresAt":1}}'
    & $t 'no oauth block' '{"other":{}}'
    & $t 'an empty token' '{"claudeAiOauth":{"accessToken":""}}'
    & $t 'not JSON' 'nope'
    & $t 'no file' $null

    # --- a Mac's Keychain -------------------------------------------------------
    & $k 'a whole login' '{"claudeAiOauth":{"accessToken":"kc-word-1","expiresAt":4102444800000}}' 0
    & $k 'a login split over lines' "{`n  `"claudeAiOauth`": {`n    `"accessToken`": `"kc-word-2`"`n  }`n}" 0
    & $k 'an expired one' '{"claudeAiOauth":{"accessToken":"kc-word-3","expiresAt":1}}' 0
    & $k 'no such item' '' 44
    & $k 'junk' 'nope' 0
    & $k 'a JSON with no claudeAiOauth' '{"mcpOAuth":{}}' 0

    # --- gh ---------------------------------------------------------------------
    $q = '{"quota_reset_date":"2026-11-01","quota_snapshots":{"premium_interactions":{"entitlement":300,"percent_remaining":87.5,"unlimited":false},"chat":{"unlimited":true,"entitlement":0,"percent_remaining":100},"completions":{"entitlement":0,"percent_remaining":100}}}'
    $qAll = '{"quota_reset_date":"2026-11-01","quota_snapshots":{"completions":{"entitlement":2000,"percent_remaining":40},"chat":{"entitlement":50,"percent_remaining":0.1},"premium_interactions":{"entitlement":300,"percent_remaining":120}}}'
    & $g 'premium only: the others unlimited or not in the plan' 0 $q ''
    & $g 'all three, premium first, never under 0' 0 $qAll ''
    & $g 'a quota with no reset date' 0 '{"quota_snapshots":{"chat":{"entitlement":50,"percent_remaining":50}}}' ''
    & $g 'no quota in the answer' 0 '{}' ''
    & $g 'an answer that is no JSON' 0 'not json' ''
    & $g 'not logged in' 1 '' "To get started with GitHub CLI, please run:  gh auth login`n"
    & $g 'no Copilot on the account' 1 '' "gh: Not Found (HTTP 404)`n"
    & $g 'unauthorized' 1 '' "gh: Bad credentials (HTTP 401)`n"
    & $g 'a failure that is news' 4 '' "`n  `ngh: Server Error (HTTP 500)`nmore`n"
    & $g 'a failure whose line ends CRLF' 1 '' "connection reset`r`nnext`r`n"
    & $g 'a failure that says nothing' 2 '' ''

    # --- codex app-server -----------------------------------------------------------
    $rl = [ordered]@{ rateLimits = [ordered]@{ primary = [ordered]@{ usedPercent = 12.5; windowDurationMins = 300; resetsAt = 1792476000 }; secondary = [ordered]@{ usedPercent = 40; windowDurationMins = 10080; resetsAt = 1792800000 }; planType = 'plus' } }
    & $x 'both windows and the plan' $null $rl $null
    & $x 'the per-limit view stands in for an empty one' $null ([ordered]@{ rateLimits = [ordered]@{ primary = $null }; rateLimitsByLimitId = [ordered]@{ codex = [ordered]@{ primary = [ordered]@{ used_percent = 7; window_minutes = 43200; resets_at = 1794000000 }; planType = 'free' } } }) $null
    & $x 'no plan named' $null ([ordered]@{ rateLimits = [ordered]@{ primary = [ordered]@{ usedPercent = 1 } } }) $null
    & $x 'no window in the answer' $null ([ordered]@{ rateLimits = [ordered]@{ primary = [ordered]@{ resetsAt = 1792476000 } } }) $null
    & $x 'a reply with no result' $null $null $null
    & $x 'the server''s error' $null $null 'not signed in'
    & $x 'a timeout' 'timed out' $null $null
    & $x 'the server exited' 'exited' $null $null
    & $x 'no codex is quiet' 'no codex CLI' $null $null
    & $x 'no Codex home is quiet' 'no Codex home at C:\Users\nv\.codex' $null $null
    & $x 'a codex older than the floor is quiet' 'codex 0.100.0 is older than 0.159.0' $null $null
    & $x 'a start that failed is news' 'did not start: access denied' $null $null
    & $x 'initialize refused' 'initialize: boom' $null $null

    # --- agy usage --json ---------------------------------------------------------
    # the reply's buckets in groups, the weekly one as the task saw it
    $bk = { param($w, $f, $t) "{`"id`":`"b`",`"window`":`"$w`",`"remaining_fraction`":$f,`"reset_time`":`"$t`"}" }
    $gr = { param($b) '{"buckets":[' + ($b -join ',') + ']}' }
    $ar = { param($g) '{"command":{"data":{"groups":[' + ($g -join ',') + ']}},"status":"SUCCESS"}' }
    $one = & $ar @(& $gr @(& $bk 'weekly' '0.9072815775871277' '2026-12-24T08:12:24Z'))
    & $a 'the weekly bucket, used = 100 - 100 x the fraction, a reset to the minute' 0 $one ''
    & $a 'a reset of 36 s rounds up to the next minute' 0 (& $ar @(& $gr @(& $bk 'weekly' '0.5' '2026-12-24T08:12:36Z'))) ''
    & $a 'a bucket at 0 is 100 used, one at 1.0 is none' 0 (& $ar @(& $gr @((& $bk 'weekly' '0' '2026-12-24T08:12:24Z'), (& $bk 'weekly' '1.0' '2026-12-25T00:00:00Z')))) ''
    & $a 'a fraction above 1 is never under 0' 0 (& $ar @(& $gr @(& $bk 'weekly' '1.5' '2026-12-24T08:12:24Z'))) ''
    & $a 'a small remainder keeps its fraction' 0 (& $ar @(& $gr @(& $bk 'weekly' '0.001' '2026-12-24T08:12:24Z'))) ''
    & $a 'two groups of two buckets, only the weekly ones kept in order' 0 (& $ar @((& $gr @((& $bk 'weekly' '0.25' '2026-12-24T08:12:24Z'), (& $bk 'daily' '0.1' '2026-12-20T00:00:00Z'))), (& $gr @((& $bk 'daily' '0.9' '2026-12-20T00:00:00Z'), (& $bk 'weekly' '0.75' '2026-12-26T00:00:00Z'))))) ''
    & $a 'a window that is not weekly is no window' 0 (& $ar @(& $gr @(& $bk 'daily' '0.5' '2026-12-24T08:12:24Z'))) ''
    & $a 'the window word is exact' 0 (& $ar @(& $gr @(& $bk 'Weekly' '0.5' '2026-12-24T08:12:24Z'))) ''
    & $a 'a bucket with no fraction is skipped' 0 (& $ar @(& $gr @('{"window":"weekly","reset_time":"2026-12-24T08:12:24Z"}', (& $bk 'weekly' '0.5' '2026-12-24T08:12:24Z')))) ''
    # $f is the JSON of the fraction as written, so a text one carries its quotes
    $one1 = { param($f, $t = '2026-12-24T08:12:24Z') & $ar @(& $gr @(& $bk 'weekly' $f $t)) }
    & $a 'a fraction as text is read' 0 (& $one1 '"0.5"') ''
    & $a 'a fraction as text with spaces is read' 0 (& $one1 '" 0.5 "') ''
    & $a 'an empty text for a fraction fails the whole answer' 0 (& $one1 '""') ''
    & $a 'a fraction that is no number fails the whole answer' 0 (& $one1 '"abc"') ''
    & $a 'a fraction of NaN fails the whole answer' 0 (& $one1 '"NaN"') ''
    & $a 'a fraction of Infinity fails the whole answer' 0 (& $one1 '"Infinity"') ''
    & $a 'a boolean for a fraction fails the whole answer' 0 (& $one1 'true') ''
    & $a 'a null fraction is skipped' 0 (& $ar @(& $gr @((& $bk 'weekly' 'null' '2026-12-24T08:12:24Z'), (& $bk 'weekly' '0.5' '2026-12-24T08:12:24Z')))) ''
    & $a 'a fraction in exponent form' 0 (& $one1 '1e-5') ''
    & $a 'a reset with an offset' 0 (& $one1 '0.5' '2026-12-24T17:12:24+09:00') ''
    & $a 'a reset with no zone' 0 (& $one1 '0.5' '2026-12-24T08:12:24') ''
    & $a 'a reset that is a number' 0 '{"command":{"data":{"groups":[{"buckets":[{"window":"weekly","remaining_fraction":0.5,"reset_time":1798099944}]}]}},"status":"SUCCESS"}' ''
    & $a 'a bucket with no reset time has no reset' 0 (& $ar @(& $gr @('{"window":"weekly","remaining_fraction":0.5}'))) ''
    & $a 'empty groups' 0 (& $ar @()) ''
    & $a 'a group with no buckets' 0 (& $ar @('{}')) ''
    & $a 'no command in the answer' 0 '{"status":"SUCCESS"}' ''
    & $a 'a status that is not SUCCESS' 0 ((& $ar @(& $gr @(& $bk 'weekly' '0.5' '2026-12-24T08:12:24Z'))) -replace '"SUCCESS"', '"ERROR"') ''
    & $a 'the status word is exact' 0 ((& $ar @(& $gr @(& $bk 'weekly' '0.5' '2026-12-24T08:12:24Z'))) -replace '"SUCCESS"', '"success"') ''
    & $a 'an answer with no status is read' 0 '{"command":{"data":{"groups":[{"buckets":[{"window":"weekly","remaining_fraction":0.5,"reset_time":"2026-12-24T08:12:24Z"}]}]}}}' ''
    & $a 'name, description and conversation_id are never read' 0 '{"command":{"data":{"groups":[{"name":"ZZMARK@example.com","description":"ZZMARK@example.com","buckets":[{"id":"b","name":"ZZMARK@example.com","description":"ZZMARK@example.com","conversation_id":"ZZMARK@example.com","window":"weekly","remaining_fraction":0.4,"reset_time":"2026-12-24T08:12:24Z"}]}]}},"response":"ZZMARK@example.com","status":"SUCCESS"}' ''
    & $a 'an answer that is no JSON' 0 'not json at all' ''
    & $a 'an answer with nothing in it' 0 '' ''
    & $a 'an empty object' 0 '{}' ''
    & $a 'a failure, whose stderr holds an email, says only its exit code' 1 '' "agy: signed in as ZZMARK@example.com failed at C:\Users\ZZMARK\agy.log`n"
    & $a 'a failure that says nothing' 2 '' ''
    & $a 'a failure that still printed usage' 3 $one ''
    & $a 'no agy at all is quiet' $null '' ''
} -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    Use-NvCulture 'en-US' {
        Use-NvTimeZone 'Korea Standard Time' {
            Use-NvClock '2026-10-20T03:00:00Z' {
                switch ([string]$In.do) {
                    'claude' {
                        try { Add-Type -AssemblyName System.Net.Http -EA Stop } catch {}
                        $resp = [System.Net.Http.HttpResponseMessage]::new([System.Enum]::ToObject([System.Net.HttpStatusCode], [int]$In.status))
                        $resp.Content = [System.Net.Http.StringContent]::new([string]$In.body)
                        if ($null -ne $In.retryAfter) { $null = $resp.Headers.TryAddWithoutValidation('Retry-After', [string]$In.retryAfter) }
                        $f = @{ Task = [System.Threading.Tasks.Task]::FromResult($resp); Request = [System.Net.Http.HttpRequestMessage]::new(); Client = [System.Net.Http.HttpClient]::new() }
                        $d = Complete-ChatqUsageFetch $f
                        return [ordered]@{ ok = [bool]$d.Ok; status = [int]$d.Status; windows = @(Get-NvOverlayUsageFetchWindows $d.Windows); why = (Get-NvOverlayUsageFetchWhy $d)
                            retryAfter = $(if ($d.RetryAfter) { [double]$d.RetryAfter } else { $null }); auth = [bool]$d.Auth
                        }
                    }
                    'token' {
                        $home1 = Join-Path $data 'claude'
                        $null = New-Item -ItemType Directory -Path $home1 -Force
                        if ($null -ne $In.raw) { [System.IO.File]::WriteAllText((Join-Path $home1 '.credentials.json'), [string]$In.raw, [System.Text.UTF8Encoding]::new($false)) }
                        $k = Get-ChatqClaudeToken -ClaudeHome $home1
                        return [ordered]@{ token = $(if ($k.Token) { [string]$k.Token } else { $null }); why = $(if ($k.Why) { [string]$k.Why } else { $null }); auth = [bool]$k.Auth }
                    }
                    'keychain' {
                        $home1 = Join-Path $data 'claude-keychain'
                        $null = New-Item -ItemType Directory -Path $home1 -Force
                        $macWas = $script:ChatIsMac
                        # found before any program of that name
                        function security {
                            if ([string]$In.raw) { ([string]$In.raw) -split "`n" }
                            $global:LASTEXITCODE = [int]$In.exit
                        }
                        try {
                            $script:ChatIsMac = $true
                            $k1 = Get-ChatqClaudeToken -ClaudeHome $home1
                        }
                        finally { $script:ChatIsMac = $macWas }
                        return [ordered]@{ token = $(if ($k1.Token) { [string]$k1.Token } else { $null }); why = $(if ($k1.Why) { [string]$k1.Why } else { $null }); auth = [bool]$k1.Auth }
                    }
                    'copilot' {
                        $dir = Join-Path $data 'gh'
                        $null = New-Item -ItemType Directory -Path $dir -Force
                        $utf8 = [System.Text.UTF8Encoding]::new($false)
                        [System.IO.File]::WriteAllText((Join-Path $dir 'out.txt'), [string]$In.out, $utf8)
                        [System.IO.File]::WriteAllText((Join-Path $dir 'err.txt'), [string]$In.err, $utf8)
                        $gh = Join-Path $dir 'gh.cmd'
                        [System.IO.File]::WriteAllText($gh, ("@echo off`r`ntype `"%~dp0out.txt`"`r`ntype `"%~dp0err.txt`" 1>&2`r`nexit /b $([int]$In.exit)`r`n"), [System.Text.Encoding]::ASCII)
                        $was = $env:CHATQ_GH
                        try {
                            $env:CHATQ_GH = $gh
                            $f = Start-ChatqCopilotFetch
                            $d = $null
                            $sw = [System.Diagnostics.Stopwatch]::StartNew()
                            while (-not $d -and $sw.Elapsed.TotalSeconds -lt 30) { $d = Complete-ChatqCopilotFetch $f -WaitMs 200 }
                        }
                        finally { $env:CHATQ_GH = $was }
                        if (-not $d) { throw 'the fake gh did not answer' }
                        return [ordered]@{ ok = [bool]$d.Ok; windows = @(Get-NvOverlayUsageFetchWindows $d.Windows); why = (Get-NvOverlayUsageFetchWhy $d); quiet = [bool]$d.Quiet }
                    }
                    'antigravity' {
                        $dir = Join-Path $data 'agy'
                        $null = New-Item -ItemType Directory -Path $dir -Force
                        $agy = Join-Path $dir 'no-such-agy.exe'
                        if ($null -ne $In.exit) {
                            $utf8 = [System.Text.UTF8Encoding]::new($false)
                            [System.IO.File]::WriteAllText((Join-Path $dir 'out.txt'), [string]$In.out, $utf8)
                            [System.IO.File]::WriteAllText((Join-Path $dir 'err.txt'), [string]$In.err, $utf8)
                            $agy = Join-Path $dir 'agy.cmd'
                            [System.IO.File]::WriteAllText($agy, ("@echo off`r`ntype `"%~dp0out.txt`"`r`ntype `"%~dp0err.txt`" 1>&2`r`nexit /b $([int]$In.exit)`r`n"), [System.Text.Encoding]::ASCII)
                        }
                        $was = $env:CHATQ_ANTIGRAVITY
                        # the tests' stand-in for agy would answer instead of the .cmd
                        $seamWas = $script:ChatOverlayAgyUsageSeam
                        try {
                            $env:CHATQ_ANTIGRAVITY = $agy
                            $script:ChatOverlayAgyUsageSeam = $null
                            $f = Start-ChatqAgyUsageFetch
                            $d = $null
                            $sw = [System.Diagnostics.Stopwatch]::StartNew()
                            while (-not $d -and $sw.Elapsed.TotalSeconds -lt 30) { $d = Complete-ChatqAgyUsageFetch $f -WaitMs 200 }
                        }
                        finally { $env:CHATQ_ANTIGRAVITY = $was; $script:ChatOverlayAgyUsageSeam = $seamWas }
                        if (-not $d) { throw 'the fake agy did not answer' }
                        return [ordered]@{ ok = [bool]$d.Ok; windows = @(Get-NvOverlayUsageFetchWindows $d.Windows); why = (Get-NvOverlayUsageFetchWhy $d); quiet = [bool]$d.Quiet }
                    }
                    'codex' {
                        $why = if ($null -ne $In.why) { [string]$In.why } else { $null }
                        $res = if ($null -ne $In.result) { Read-NvOverlayUsageFetchValue $In.result } else { $null }
                        $err = if ($null -ne $In.error) { [string]$In.error } else { $null }
                        $done = [pscustomobject]@{ Ok = (-not $why); Why = $why; Results = @(, $res); Errors = @(, $err) }
                        $d = Complete-ChatqCodexUsageFetch @{ Done = $null; Rpc = @{ Done = $done } }
                        return [ordered]@{ ok = [bool]$d.Ok; windows = @(Get-NvOverlayUsageFetchWindows $d.Windows); planType = $(if ($d.PlanType) { [string]$d.PlanType } else { $null }); why = (Get-NvOverlayUsageFetchWhy $d); quiet = [bool]$d.Quiet }
                    }
                }
                throw "no such do: $($In.do)"
            }
        }
    }
}
