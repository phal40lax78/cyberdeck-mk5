# The phone's Status, golden: Get-ChatqPhoneStatusReport (src/phone.ps1) over
# a data/ of the case's own, its jobs and usage files built as the board's
# are (tests/vectors/board.ps1). Loaded by tests\vectors.ps1.

function New-NvStatusLine([string]$Clock) {
    # one prompt typed into a chat at 2026-10-15 <Clock> UTC
    $r = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = 'go on' }; uuid = "u-$Clock"; timestamp = "2026-10-15T$($Clock):00.000Z"; sessionId = 's-1' }
    return (ConvertTo-NvJson $r -Compress)
}

function New-NvStatusFile([string]$Name, [string]$Typed, [string]$Mtime = '08:00') {
    return [ordered]@{ path = $Name; lines = @(, (New-NvStatusLine $Typed)); mtime = "2026-10-15T$($Mtime):00.0000000Z" }
}

function New-NvStatusAsked([int]$N, [System.Collections.IDictionary]$More) {
    # a job parked on a question since 07:00, its chat in data/s<n>.jsonl;
    # history is there as in every job file chatq writes, for the close to add to
    $set = [ordered]@{ sessionId = "s-$N"; path = "%ROOT%/s$N.jsonl"; endedAt = '2026-10-15T07:00:00.0000000Z'; result = [ordered]@{ kind = 'question'; reason = 'asks which branch' }; history = @() }
    if ($More) { foreach ($k in @($More.Keys)) { $set[$k] = $More[$k] } }
    return (New-NvBoardJob $N 'needs-input' $set)
}

function New-NvStatusLong([string]$Fifteen, [string]$Sixteen) {
    # sixteen failed jobs: fourteen titles of 30, then the two given
    $jobs = @(foreach ($n in 1..14) { New-NvBoardJob $n 'failed' ([ordered]@{ title = (Get-NvBoardLine 30) }) })
    $jobs += New-NvBoardJob 15 'failed' ([ordered]@{ title = $Fifteen })
    $jobs += New-NvBoardJob 16 'failed' ([ordered]@{ title = $Sixteen })
    return (New-NvBoardInput $jobs $null $null)
}

Register-NvVector -Name 'phone-status' -About 'Get-ChatqPhoneStatusReport (src/phone.ps1), golden: queue/j<n>.json as the board vector makes them, state.json, config.json and overlay.json as given, files under data/ written at mtime, $HOME and CLAUDE_CONFIG_DIR under data/home, the watcher running, the clock at now in zone and the culture, whose --culture argument the answer carries. %ROOT% is the data folder. report: the text; jobs: each job''s state and result reason afterwards (one answered in its chat is skipped); log: jobs.log without its stamps.' -Cases {
    $india = 'India Standard Time'
    $smile = [char]::ConvertFromUtf32(0x1F600)
    $rv = [ordered]@{ '5h' = 20; week = 10 }
    $five = '2026-10-15T11:30:00Z'
    $week = '2026-10-18T09:00:00Z'

    New-NvBoardCase 'no jobs, no usage' (New-NvBoardInput @() $null $null)
    New-NvBoardCase 'a job of each state' (New-NvBoardInput @(
            (New-NvBoardJob 1 'queued'),
            (New-NvBoardJob 2 'running'),
            (New-NvBoardJob 3 'needs-input'),
            (New-NvBoardJob 4 'failed'),
            (New-NvBoardJob 5 'done' ([ordered]@{ endedAt = '2026-10-15T08:00:00.0000000Z' })),
            (New-NvBoardJob 6 'skipped'),
            (New-NvBoardJob 7 'cancelled')
        ) $null $null)
    New-NvBoardCase 'a running job waiting on a permit' (New-NvBoardInput @(
            (New-NvBoardJob 1 'running' ([ordered]@{ permitWaiting = [ordered]@{ tool = 'Bash'; until = '2026-10-15T09:30:00.0000000Z' } })),
            (New-NvBoardJob 2 'queued')
        ) $null $null)
    New-NvBoardCase 'titles of 30, 31 and a pair at the cut' (New-NvBoardInput @(
            (New-NvBoardJob 1 'failed' ([ordered]@{ title = (Get-NvBoardLine 30) })),
            (New-NvBoardJob 2 'failed' ([ordered]@{ title = (Get-NvBoardLine 31) })),
            (New-NvBoardJob 3 'failed' ([ordered]@{ title = (Get-NvBoardLine 28) + $smile + 'tail' })),
            (New-NvBoardJob 4 'failed' ([ordered]@{ title = "  two`nlines   here  " }))
        ) $null $null)
    New-NvBoardCase 'a reserve wait and a spare wait' (New-NvBoardInput @(
            (New-NvBoardJob 1 'queued'),
            (New-NvBoardJob 2 'queued' ([ordered]@{ provider = 'codex' })),
            (New-NvBoardJob 3 'queued' ([ordered]@{ whenSpare = 30 }))
        ) $null $null (New-NvBoardUsage $rv @(@{ Windows = @(, @('5h', 50, $five)) }, @{ Provider = 'Codex'; Home = '%ROOT%/home/.codex'; Windows = @(, @('5h', 85, $five)) })))
    $side = @(
        (New-NvBoardJob 1 'running'),
        (New-NvBoardJob 2 'running' ([ordered]@{ provider = 'codex' })),
        (New-NvBoardJob 3 'queued'),
        (New-NvBoardJob 4 'queued' ([ordered]@{ provider = 'codex' }))
    )
    New-NvBoardCase 'slots 3: every run named' (New-NvBoardInput $side $null ([ordered]@{ slots = 3 }))
    New-NvBoardCase 'slots 1: the first run alone' (New-NvBoardInput $side $null $null)
    New-NvBoardCase 'limited windows, in the status line and the usage' (New-NvBoardInput @(
            (New-NvBoardJob 1 'queued')
        ) $null ([ordered]@{ blocked = [ordered]@{ claude = [ordered]@{ until = '2026-10-15T11:30:00.0000000Z'; type = 'five-hour'; source = 'probe' }; codex = [ordered]@{ until = '2026-10-18T09:00:00.0000000Z'; type = 'weekly'; source = 'probe' } } }) (New-NvBoardUsage $null @(@{ Windows = @(@('5h', 97, $five), @('week', 40, $week)) }, @{ Provider = 'Codex'; Home = '%ROOT%/home/.codex'; Windows = @(@('5h', 3, $five), @('week', 96, $week)) })))
    New-NvBoardCase 'a provider at 0% is kept' (New-NvBoardInput @() $null $null (New-NvBoardUsage $null @(@{ Windows = @(@('5h', 0, $five), @('week', 0, $week)) })))
    New-NvBoardCase 'a stale figure says when it was read' (New-NvBoardInput @() $null $null (New-NvBoardUsage $null @(@{ AgoMin = 35; Windows = @(, @('5h', 37, $five)) })))
    New-NvBoardCase 'a stale figure, de-DE' (New-NvBoardInput @(
            (New-NvBoardJob 1 'queued' ([ordered]@{ notBefore = '2026-10-15T20:00:00.0000000Z' }))
        ) $null $null (New-NvBoardUsage $null @(@{ AgoMin = 1500; Windows = @(, @('week', 37, $week)) }))) 'de-DE'
    New-NvBoardCase 'exactly 700' (New-NvStatusLong (Get-NvBoardLine 30) (Get-NvBoardLine 1))
    New-NvBoardCase '701 is cut to 699 and an ellipsis' (New-NvStatusLong (Get-NvBoardLine 30) (Get-NvBoardLine 2))
    New-NvBoardCase 'a pair across the cut is left out whole' (New-NvStatusLong (Get-NvBoardLine 30) ((Get-NvBoardLine 8) + $smile + (Get-NvBoardLine 8)))
    New-NvBoardCase 'state only listening: the lanes are scanned' (New-NvBoardInput @(
            (New-NvBoardJob 1 'queued')
        ) $null ([ordered]@{ listening = $true; blocked = [ordered]@{ claude = [ordered]@{ until = '2026-10-15T11:30:00.0000000Z'; type = 'five-hour'; source = 'probe' } } }))

    New-NvBoardCase 'answered in the chat: closed, and left out' (New-NvBoardInput @(
            (New-NvStatusAsked 1),
            (New-NvBoardJob 2 'queued')
        ) $null $null ([ordered]@{ files = @(, (New-NvStatusFile 's1.jsonl' '07:30')) }))
    New-NvBoardCase 'typed exactly when it stopped: not closed' (New-NvBoardInput @(
            (New-NvStatusAsked 1)
        ) $null $null ([ordered]@{ files = @(, (New-NvStatusFile 's1.jsonl' '07:00')) }))
    New-NvBoardCase 'a transcript not written since: not read' (New-NvBoardInput @(
            (New-NvStatusAsked 1)
        ) $null $null ([ordered]@{ files = @(, (New-NvStatusFile 's1.jsonl' '07:30' '06:59')) }))
    New-NvBoardCase 'another provider, no path, no session, no end, no file' (New-NvBoardInput @(
            (New-NvStatusAsked 1 ([ordered]@{ provider = 'codex' })),
            (New-NvStatusAsked 2 ([ordered]@{ path = $null })),
            (New-NvStatusAsked 3 ([ordered]@{ sessionId = $null })),
            (New-NvStatusAsked 4 ([ordered]@{ endedAt = $null })),
            (New-NvStatusAsked 5)
        ) $null $null ([ordered]@{ files = @((New-NvStatusFile 's1.jsonl' '07:30'), (New-NvStatusFile 's3.jsonl' '07:30'), (New-NvStatusFile 's4.jsonl' '07:30')) }))
} -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    $stHome = Join-Path $data 'home'
    function Get-ChatqHomeDir {
        param([string]$Provider, [string]$Override)
        if ($Override) { return $Override }
        return (Join-Path $stHome $(if ($Provider -eq 'codex') { '.codex' } else { '.claude' }))
    }
    $stCache = ${function:Read-ChatqUsageCache}
    function Read-ChatqUsageCache {
        param([string]$ConfigDir)
        if (-not $ConfigDir) { $ConfigDir = $stHome }
        & $stCache $ConfigDir
    }
    function Test-ChatqWatcherAlive { return $true }
    $wasConfigDir = $env:CLAUDE_CONFIG_DIR
    $wasCodex = $script:ChatCodexHome
    $env:CLAUDE_CONFIG_DIR = Join-Path $stHome '.claude'
    $script:ChatCodexHome = $null
    try {
        Use-NvCulture ([string]$In.culture) {
            Use-NvTimeZone ([string]$In.zone) {
                Use-NvClock ([string]$In.now) {
                    $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
                    $null = New-Item -ItemType Directory -Path $script:ChatqLogDir -Force
                    foreach ($e in (Get-NvBoardList $In 'jobs')) {
                        $job = Get-NvBoardJobFile $e
                        if ($job.Contains('path')) { $job['path'] = ([string]$job['path']).Replace('%ROOT%', $data) }
                        Write-NvBoardText (Join-Path $script:ChatqQueueDir "j$([int]$e.n).json") (ConvertTo-NvJson $job)
                    }
                    if ($In.PSObject.Properties['state']) { Write-NvBoardText $script:ChatqStatePath (ConvertTo-NvJson $In.state) }
                    if ($In.PSObject.Properties['config']) { Write-NvBoardText $script:ChatqConfigPath (ConvertTo-NvJson $In.config) }
                    if ($In.PSObject.Properties['overlay']) {
                        $root = $data.Replace('\', '\\')
                        Write-NvBoardText $script:ChatOverlayPath ((ConvertTo-NvJson $In.overlay).Replace('%ROOT%', $root))
                    }
                    foreach ($x in (Get-NvBoardList $In 'files')) {
                        $f = Join-Path $data ([string]$x.path)
                        Write-NvBoardText $f ((@($x.lines) | ForEach-Object { [string]$_ + "`n" }) -join '')
                        [System.IO.File]::SetLastWriteTimeUtc($f, [datetime]::Parse([string]$x.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime())
                    }
                    $report = Get-ChatqPhoneStatusReport
                    $jobs = @(foreach ($e in (Get-NvBoardList $In 'jobs')) {
                            $now = Read-NvJson ([System.IO.File]::ReadAllText((Join-Path $script:ChatqQueueDir "j$([int]$e.n).json")))
                            [ordered]@{ id = $now.id; state = $now.state; reason = $(if ($now.PSObject.Properties['result'] -and $now.result) { $now.result.reason } else { $null }) }
                        })
                    $logFile = Join-Path $script:ChatqLogDir 'jobs.log'
                    $log = @(if (Test-Path -LiteralPath $logFile) {
                            [System.IO.File]::ReadAllLines($logFile) | ForEach-Object { $_ -replace '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '' }
                        })
                    return [ordered]@{ culture = (Get-NvBoardCulture); report = $report; jobs = $jobs; log = $log }
                }
            }
        }
    }
    finally {
        $env:CLAUDE_CONFIG_DIR = $wasConfigDir
        $script:ChatCodexHome = $wasCodex
        Exit-NvData
    }
}
