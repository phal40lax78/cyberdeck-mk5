# tests/vectors/outbox-send.ps1: the outbox's sender, Send-ChatqOutbox and
# Send-ChatqOutboxFile (src/phone.ps1), as chatqd outbox does it
# (native/crates/chatq-send/src/outbox.rs). The generator for
# native/vectors/outbox-send.json; the runner is
# native/crates/chatq-send/tests/outbox_send_vectors.rs.
#
# Every case is the whole sender over a data/ of its own: `files` any file
# under data/ by its path, `ago` minutes its write time is before the clock,
# `jobs` the queue's, `locks` files held with no sharing while it runs,
# `send` what Send-ChatqAlert answers. Send-ChatqAlert and
# Send-ChatqHeldSummary are stubs that record what they were asked, in order.
# The clock is pinned and the zone UTC.
#
# An answer is how many went, the calls, the files left in data/outbox and
# data/logs/outbox.log's lines.

$script:NvObNow = '2026-10-15T05:00:00.000Z'

function New-NvObCase([string]$Name, $Fields) {
    $i = [ordered]@{ jobs = @(); files = @(); locks = @(); send = [ordered]@{ sent = $true; report = @('toast') } }
    foreach ($k in $Fields.Keys) { $i[$k] = $Fields[$k] }
    [ordered]@{ name = $Name; input = $i }
}

# an alert's file; `Ago` is both its `at` and its write time
function Get-NvObAlert([string]$File, $Fields, [int]$Ago = 1) {
    $a = [ordered]@{ event = 'done'; text = 'it is done'; priority = 1 }
    foreach ($k in $Fields.Keys) { $a[$k] = $Fields[$k] }
    if (-not $Fields.Contains('at')) { $a['at'] = [datetime]::Parse($script:NvObNow, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime().AddMinutes(-$Ago).ToString("yyyy-MM-ddTHH:mm:ss.fff'Z'", $script:NvInv) }
    [ordered]@{ path = "outbox/$File"; text = (ConvertTo-NvJson $a -Compress); ago = $Ago }
}

function Invoke-NvObRun($In, [string]$Dir) {
    $script:NvObCalls = [System.Collections.Generic.List[object]]::new()
    $script:NvObLog = [System.Collections.Generic.List[string]]::new()
    $script:NvObSend = $In.send
    function Write-ChatqOutboxLog { param([string]$Text) [void]$script:NvObLog.Add($Text) }
    function Send-ChatqHeldSummary { [void]$script:NvObCalls.Add([ordered]@{ summary = $true }); return $true }
    function Send-ChatqAlert {
        param([string]$Event, [string]$Text, [int]$Priority, $Job, [string]$UsageKind, $SeenAt)
        $seen = $SeenAt.ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ss.fff'Z'", $script:NvInv)
        # a queued job is its file, dates and all, which the two PowerShells
        # read apart: the fields that say which job and which chat
        $who = $null
        if ($Job) {
            $who = [ordered]@{}
            foreach ($n in 'id', 'seq', 'state', 'sessionId', 'provider', 'title', 'path', 'cwd', 'home', 'live', 'task') {
                if ($Job.PSObject.Properties[$n]) { $who[$n] = $Job.$n }
            }
        }
        [void]$script:NvObCalls.Add([ordered]@{ event = $Event; text = $Text; priority = $Priority; job = $who; usageKind = $UsageKind; seenAt = $seen })
        $script:ChatqAlertReport = @($script:NvObSend.report)
        return [bool]$script:NvObSend.sent
    }
    $open = [System.Collections.Generic.List[object]]::new()
    try {
        foreach ($l in @($In.locks)) { $open.Add([IO.File]::Open((Join-Path $Dir ([string]$l)), 'OpenOrCreate', 'ReadWrite', 'None')) }
        Use-NvTimeZone 'UTC' { Use-NvClock $script:NvObNow { $script:NvObSent = Send-ChatqOutbox } }
    }
    finally { foreach ($o in $open) { $o.Dispose() } }
    return $script:NvObSent
}

Register-NvVector -Name 'outbox-send' -About 'Send-ChatqOutbox and Send-ChatqOutboxFile (src/phone.ps1) over a data folder of the case''s own, Send-ChatqAlert and Send-ChatqHeldSummary stubs, the clock 2026-10-15T05:00Z and the zone UTC. calls: what the stubs were asked, in order; left: the files still in data/outbox; log: data/logs/outbox.log''s lines' -Cases {
    $sid = '11111111-2222-3333-4444-555555555555'
    $chat = [ordered]@{ event = 'needs input'; priority = 2; sessionId = $sid; title = 'the chat'; path = 'C:\nv\t.jsonl'; cwd = 'C:\nv\app'; home = $null; provider = 'claude' }
    $queued = [ordered]@{ id = 'j1'; seq = 1; state = 'queued'; provider = 'claude'; kind = 'prompt'; sessionId = $sid; title = 'the job'; createdAt = '2026-10-15T04:00:00.000Z' }
    $over = [ordered]@{ id = 'j1'; seq = 1; state = 'done'; provider = 'claude'; kind = 'prompt'; sessionId = $sid; title = 'the job'; createdAt = '2026-10-15T04:00:00.000Z' }
    $heads = [ordered]@{ event = 'usage'; text = '5h at 91%'; priority = 1; kind = 'soon' }
    New-NvObCase 'nothing to send' @{}
    New-NvObCase 'a usage heads-up' @{ files = @(Get-NvObAlert 'a.json' $heads) }
    New-NvObCase 'the oldest first, then by name' @{ files = @(
            (Get-NvObAlert 'b.json' ([ordered]@{ text = 'third' }) 1)
            (Get-NvObAlert 'c.json' ([ordered]@{ text = 'first' }) 5)
            (Get-NvObAlert 'a.json' ([ordered]@{ text = 'second' }) 1)) }
    New-NvObCase 'no event' @{ files = @([ordered]@{ path = 'outbox/a.json'; text = '{"text":"x"}'; ago = 1 }) }
    New-NvObCase 'an empty event' @{ files = @([ordered]@{ path = 'outbox/a.json'; text = '{"event":"","text":"x"}'; ago = 1 }) }
    New-NvObCase 'an empty file' @{ files = @([ordered]@{ path = 'outbox/a.json'; text = ''; ago = 1 }) }
    New-NvObCase 'not a json file left alone' @{ files = @([ordered]@{ path = 'outbox/a.json.tmp'; text = '{'; ago = 1 }) }
    New-NvObCase '30 minutes old' @{ files = @(Get-NvObAlert 'a.json' ([ordered]@{}) 30) }
    New-NvObCase '31 minutes old' @{ files = @(Get-NvObAlert 'a.json' ([ordered]@{}) 31) }
    New-NvObCase 'no at, the write time' @{ files = @([ordered]@{ path = 'outbox/a.json'; text = '{"event":"done","text":"x","priority":1}'; ago = 2 }) }
    New-NvObCase 'no at, an old write time' @{ files = @([ordered]@{ path = 'outbox/a.json'; text = '{"event":"done","text":"x","priority":1}'; ago = 45 }) }
    New-NvObCase 'no priority' @{ files = @([ordered]@{ path = 'outbox/a.json'; text = '{"event":"done","text":"x"}'; ago = 2 }) }
    New-NvObCase 'a live chat' @{ files = @(Get-NvObAlert 'a.json' $chat) }
    New-NvObCase 'a live chat with no provider' @{ files = @(Get-NvObAlert 'a.json' ([ordered]@{ sessionId = $sid })) }
    New-NvObCase 'a queued job' @{ jobs = @($queued); files = @(Get-NvObAlert 'a.json' ([ordered]@{ sessionId = $sid; jobId = 'j1' })) }
    New-NvObCase 'a job no longer queued' @{ jobs = @($over); files = @(Get-NvObAlert 'a.json' ([ordered]@{ sessionId = $sid; jobId = 'j1' })) }
    New-NvObCase 'a job that is gone' @{ files = @(Get-NvObAlert 'a.json' ([ordered]@{ sessionId = $sid; jobId = 'j1' })) }
    New-NvObCase 'a queued job and no chat' @{ jobs = @($queued); files = @(Get-NvObAlert 'a.json' ([ordered]@{ jobId = 'j1' })) }
    New-NvObCase 'a task' @{ files = @(Get-NvObAlert 'a.json' ([ordered]@{ text = 'finished in 2 min'; title = 'Package'; kind = 'task' })) }
    New-NvObCase 'a reset' @{ files = @(Get-NvObAlert 'a.json' ([ordered]@{ event = 'usage'; text = 'reset'; priority = 0; kind = 'reset' })) }
    New-NvObCase 'not sent' @{ send = [ordered]@{ sent = $false; report = @('quiet hours', 'held') }; files = @(Get-NvObAlert 'a.json' ([ordered]@{})) }
    New-NvObCase 'the sender holds its lock' @{ locks = @('outbox.lock'); files = @(Get-NvObAlert 'a.json' ([ordered]@{})) }
    New-NvObCase 'something held, then the outbox' @{ files = @(([ordered]@{ path = 'held.jsonl'; text = "{}`n"; ago = 1 }), (Get-NvObAlert 'a.json' ([ordered]@{}))) }
} -Expect {
    param($In, $Name)
    $dir = Enter-NvData $Name
    $u8 = $script:NvUtf8
    $now = [datetime]::Parse($script:NvObNow, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime()
    $null = New-Item -ItemType Directory -Path (Join-Path $dir 'outbox') -Force
    foreach ($j in @($In.jobs)) {
        $qd = Join-Path $dir 'queue'
        $null = New-Item -ItemType Directory -Path $qd -Force
        [IO.File]::WriteAllBytes((Join-Path $qd "$([string]$j.id).json"), $u8.GetBytes((ConvertTo-NvJson $j -Compress)))
    }
    foreach ($f in @($In.files)) {
        $p = Join-Path $dir ([string]$f.path).Replace('/', '\')
        [IO.File]::WriteAllBytes($p, $u8.GetBytes([string]$f.text))
        [IO.File]::SetLastWriteTimeUtc($p, $now.AddMinutes(-[int]$f.ago))
    }
    $n = Invoke-NvObRun $In $dir
    $left = @(Get-ChildItem -LiteralPath (Join-Path $dir 'outbox') -File | ForEach-Object { $_.Name })
    [ordered]@{ sent = [int]$n; calls = @($script:NvObCalls); left = @($left | Sort-Object); log = @($script:NvObLog) }
}
