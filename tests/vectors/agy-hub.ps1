# tests/vectors/agy-hub.ps1: native/vectors/agy-hub.json, the live hub of an
# Antigravity home (Get-ChatAgyHub, src/agyhub.ps1) that agy_hub
# (native/crates/chatq-core/src/runpre.rs) finds the same. Input {files,
# procs}: the files of <home>\daemon, each {name, text, mtime} with mtime in
# Unix seconds (none: no daemon folder), and the running processes as pid ->
# start in Unix seconds. Answer {found, port, pid}: the newest file by write
# time whose JSON is a hub's (subclientType hub, a pid and an httpPort) and
# whose pid runs and started no later than the file's write. Read by
# native/crates/chatq-core/tests/agy_hub_vectors.rs.

function New-NvHubText([int]$ProcId, [int]$Port, [string]$Type = 'hub') {
    # what a hub writes; the token is a made-up one
    return (ConvertTo-NvJson ([ordered]@{ pid = $ProcId; httpPort = $Port; csrfToken = 'fake-csrf-0000'; subclientType = $Type }) -Compress)
}

Register-NvVector -Name 'agy-hub' -About 'Get-ChatAgyHub (src/agyhub.ps1): the live hub of an Antigravity home from its daemon\hub_*.json files and the processes that run: {files [{name, text, mtime}] or null, procs {pid: start}} (times in Unix seconds) -> {found, port, pid}' -Cases {
    $hub = { param($n, $p, $port, $m, $type) [ordered]@{ name = $n; text = (New-NvHubText $p $port $(if ($type) { $type } else { 'hub' })); mtime = $m } }
    $cases = @(
        @('one live hub', @((& $hub 'hub_5000.json' 100 5000 2000)), @{ '100' = 1000 }),
        @('the newest write wins', @((& $hub 'hub_5000.json' 100 5000 2000), (& $hub 'hub_5001.json' 101 5001 3000)), @{ '100' = 1000; '101' = 1000 }),
        @('the newest is stale: a dead pid, the next one', @((& $hub 'hub_5000.json' 100 5000 2000), (& $hub 'hub_5001.json' 101 5001 3000)), @{ '100' = 1000 }),
        @('a pid reused after the file was written', @((& $hub 'hub_5000.json' 100 5000 2000)), @{ '100' = 2500 }),
        @('a start in the same second as the write', @((& $hub 'hub_5000.json' 100 5000 2000)), @{ '100' = 2000 }),
        @('a dead pid', @((& $hub 'hub_5000.json' 100 5000 2000)), @{}),
        @('a subclientType that is not hub', @((& $hub 'hub_5000.json' 100 5000 2000 'agent')), @{ '100' = 1000 }),
        @('a file that is not a hub_ file', @([ordered]@{ name = 'other_5000.json'; text = (New-NvHubText 100 5000); mtime = 2000 }), @{ '100' = 1000 }),
        @('unreadable JSON, then a live hub', @([ordered]@{ name = 'hub_5002.json'; text = '{"pid": 100, "httpPo'; mtime = 3000 }, (& $hub 'hub_5000.json' 100 5000 2000)), @{ '100' = 1000 }),
        @('JSON with no port', @([ordered]@{ name = 'hub_5000.json'; text = '{"pid":100,"subclientType":"hub"}'; mtime = 2000 }), @{ '100' = 1000 }),
        @('an empty folder', @(), @{ '100' = 1000 }),
        @('no daemon folder', $null, @{ '100' = 1000 })
    )
    foreach ($c in $cases) { [ordered]@{ name = $c[0]; input = [ordered]@{ files = $c[1]; procs = $c[2] } } }
} -Expect {
    param($In, $Name)
    $agyHome = Join-Path (Enter-NvData $Name) 'agy'
    if ($null -ne $In.files) {
        $dir = Join-Path $agyHome 'daemon'
        $null = New-Item -ItemType Directory -Path $dir -Force
        foreach ($f in @($In.files)) {
            $p = Join-Path $dir $f.name
            [IO.File]::WriteAllText($p, [string]$f.text, $script:NvUtf8)
            (Get-Item -LiteralPath $p).LastWriteTimeUtc = [DateTimeOffset]::FromUnixTimeSeconds([long]$f.mtime).UtcDateTime
        }
    }
    $procs = $In.procs
    $h = Get-ChatAgyHub $agyHome -StartOf {
        param($ProcId)
        $p = $procs.PSObject.Properties[[string]$ProcId]
        if ($p) { [DateTimeOffset]::FromUnixTimeSeconds([long]$p.Value).UtcDateTime } else { $null }
    }
    if (-not $h) { return [ordered]@{ found = $false; port = $null; pid = $null } }
    return [ordered]@{ found = $true; port = $h.Port; pid = $h.Pid }
}
