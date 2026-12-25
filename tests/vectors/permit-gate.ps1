# tests/vectors/permit-gate.ps1: native/vectors/permit-gate.json.
# A run's permission requests over a series of ticks, as
# Update-ChatqPermitRequests of src/permit.ps1 takes them. Read by
# native/crates/chatq-core/tests/permit_gate_vectors.rs, which holds
# chatq_core::permittick to every answer, call and sent.json of a tick, and
# chatq_core::permitgate to one rule: at no tick may PowerShell have acted
# where the gate said no. (The gate may say yes where nothing is done, and
# a tick marked quiet is one where it must say no.)
#
# Run for real, over a sandbox data/ and config.json: all of it, the request
# files in a folder of the case's own and the sent.json it writes. Stubbed
# (calls recorded, in `lines`): Send-ChatqPermitAlert (the push is the alert sender's),
# Set-ChatqPermitEntry and Write-ChatqPermitLine (the registry and the log
# they write), Save-ChatqJob, Find-ChatqExe and Get-ChatqCliVersion.
#
# A tick is `at` seconds from the case's start, its ops done first. `acted`
# is any call recorded, a sent.json that came or went, or Open's keys not the
# ones the tick began with; a request seen for the first time, and one read
# as withdrawn before it is sent (Seen.done), are not acts: the gate is not
# asked to answer for them.

$script:NvGateStart = [datetime]::new(2026, 10, 15, 9, 0, 0, [System.DateTimeKind]::Utc)

function Get-NvGateStamp([int]$Secs) {
    return $script:NvGateStart.AddSeconds($Secs).ToString('yyyy-MM-ddTHH:mm:ss.fffffff') + 'Z'
}

function New-NvGateReq([string]$Rid, [int]$Until = 600, $Over = $null) {
    # a request as the bridge writes it, its digest made here
    $b = [ordered]@{ v = 1; rid = $Rid; run = 'run1'; tool = 'Bash'; inputRaw = '{"command":"ls"}'; toolUseId = "tu-$Rid"; until = (Get-NvGateStamp $Until); digest = $null }
    # a plain hashtable's keys come in another order in each pwsh 7 process: sorted here
    if ($Over) { foreach ($k in @($Over.Keys | Sort-Object)) { $b[$k] = $Over[$k] } }
    if (-not $Over -or -not $Over.Contains('digest')) { $b['digest'] = Get-ChatqPermitDigest $Rid ([string]$b['tool']) ([string]$b['inputRaw']) }
    return $b
}

function New-NvGateWrite([string]$Rid, $Body) { return [ordered]@{ op = 'write'; file = "$Rid.req.json"; body = $Body; text = $null; id = $null; name = $null } }
function New-NvGateText([string]$File, [string]$Text) { return [ordered]@{ op = 'write'; file = $File; body = $null; text = $Text; id = $null; name = $null } }
function New-NvGateDelete([string]$Rid) { return [ordered]@{ op = 'delete'; file = "$Rid.req.json"; body = $null; text = $null; id = $null; name = $null } }
function New-NvGateTool([string]$Id, [string]$Name = 'Bash') { return [ordered]@{ op = 'tool'; file = $null; body = $null; text = $null; id = $Id; name = $Name } }
function New-NvGateGone { return [ordered]@{ op = 'gone'; file = $null; body = $null; text = $null; id = $null; name = $null } }

function New-NvGateTick([int]$At, $Ops = @(), [switch]$Quiet) {
    return [ordered]@{ at = $At; ops = @($Ops); quiet = [bool]$Quiet }
}

function New-NvGateCase([string]$Name, $Ticks, $Over = $null) {
    $in = [ordered]@{ start = (Get-NvGateStamp 0); runId = 'run1'; waitMinutes = 10; config = 'on'; pushFails = $false; askedBefore = 0; ticks = @($Ticks) }
    if ($Over) { foreach ($k in @($Over.Keys | Sort-Object)) { $in[$k] = $Over[$k] } }
    return [ordered]@{ name = $Name; input = $in }
}

function Get-NvGateSent([string]$Dir) {
    # each sent.json's text, by its name
    $o = [ordered]@{}
    if (-not (Test-Path -LiteralPath $Dir)) { return $o }
    $n = [string[]]@(Get-ChildItem -LiteralPath $Dir -Filter '*.sent.json' -File | ForEach-Object { $_.Name })
    [Array]::Sort($n, [StringComparer]::Ordinal)
    foreach ($f in $n) { $o[$f] = [IO.File]::ReadAllText((Join-Path $Dir $f)) -replace "`r`n", "`n" }
    return $o
}

function Get-NvGateKeys($H) {
    $k = [string[]]@($H.Keys)
    [Array]::Sort($k, [StringComparer]::Ordinal)
    return $k
}

function Invoke-NvGate($In, [string]$Case) {
    $gLog = [System.Collections.Generic.List[string]]::new()
    function Send-ChatqPermitAlert {
        param($Job, $Req, $Run)
        $gLog.Add("push $($Req.rid)")
        if ($In.pushFails) { return [pscustomobject]@{ Sent = $false; Aid = $null; Error = 'no phone' } }
        return [pscustomobject]@{ Sent = $true; Aid = "aid-$($Req.rid)"; Error = $null }
    }
    function Set-ChatqPermitEntry { param([string]$Rid, [string]$State) $gLog.Add("entry $Rid $State"); return $true }
    function Write-ChatqPermitLine { param([string]$Rid, $Job, [string]$Tool, [string]$What) $gLog.Add("line $Rid $What") }
    function Save-ChatqJob { param($Job, [switch]$Existing) $gLog.Add('save') }
    function Find-ChatqExe { param([string]$Provider) 'C:\tools\claude.exe' }
    function Get-ChatqCliVersion { param([string]$Exe, [switch]$Fresh) '2.1.283' }

    $null = Enter-NvData $Case
    $dir = Join-Path (Join-Path $script:ChatqData 'permit') 'j1'
    $null = New-Item -ItemType Directory -Path $dir -Force
    $cfg = [ordered]@{
        permit = [ordered]@{ on = ([string]$In.config -ne 'off') }
        reply = [ordered]@{
            on = $true
            topic = [ordered]@{ value = 'topic-one'; protected = $false }
            key = [ordered]@{ value = 'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8'; protected = $false }
        }
        join = [ordered]@{ apiKey = 'k1'; device = 'd1' }
    }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $script:ChatqConfigPath) -Force
    [IO.File]::WriteAllText($script:ChatqConfigPath, (ConvertTo-NvJson $cfg), $script:NvUtf8)
    $job = [pscustomobject]@{ id = 'j1'; seq = 7; title = 'T'; provider = 'claude'; mode = 'default'; permitWaiting = $null }
    $script:ChatqPermitAsked.Clear()
    $results = [System.Collections.Generic.List[object]]::new()
    Use-NvTimeZone 'UTC' {
        Use-NvClock (Get-NvGateStamp 0) {
            $tools = @{}
            $run = [pscustomobject]@{
                JobId = 'j1'; RunId = [string]$In.runId; Dir = $dir; WaitMinutes = [int]$In.waitMinutes
                St = [pscustomobject]@{ ToolIds = $tools }; Seen = @{}; Open = @{}
            }
            for ($i = 0; $i -lt [int]$In.askedBefore; $i++) { $script:ChatqPermitAsked.Add((Get-Date).AddMinutes(-10)) }
            foreach ($t in @($In.ticks)) {
                Set-NvClock (Get-NvGateStamp ([int]$t.at))
                foreach ($op in @($t.ops)) {
                    switch ([string]$op.op) {
                        'write' {
                            $text = if ($null -ne $op.text) { [string]$op.text } else { ConvertTo-NvJson $op.body }
                            [IO.File]::WriteAllText((Join-Path $dir ([string]$op.file)), $text, $script:NvUtf8)
                        }
                        'delete' { Remove-Item -LiteralPath (Join-Path $dir ([string]$op.file)) -Force }
                        'tool' { $tools[[string]$op.id] = [string]$op.name }
                        'gone' { Remove-Item -LiteralPath $dir -Recurse -Force }
                        default { throw "permit-gate: no op '$($op.op)'" }
                    }
                }
                $sentBefore = (Get-NvGateSent $dir).Keys -join ','
                $openBefore = (Get-NvGateKeys $run.Open) -join ','
                $gLog.Clear()
                $asking = [bool](Update-ChatqPermitRequests $job $run)
                $seen = [ordered]@{}
                foreach ($k in (Get-NvGateKeys $run.Seen)) { $seen[$k] = [ordered]@{ first = ([datetime]$run.Seen[$k].First).ToUniversalTime().ToString('o'); done = [bool]$run.Seen[$k].Done } }
                $open = [ordered]@{}
                foreach ($k in (Get-NvGateKeys $run.Open)) { $open[$k] = [ordered]@{ until = ([datetime]$run.Open[$k].Until).ToUniversalTime().ToString('o'); tool = [string]$run.Open[$k].Tool } }
                $sent = Get-NvGateSent $dir
                $acted = ($gLog.Count -gt 0) -or ($sentBefore -cne ($sent.Keys -join ',')) -or ($openBefore -cne ($open.Keys -join ','))
                $results.Add([ordered]@{ acted = [bool]$acted; asking = $asking; seen = $seen; open = $open; lines = @($gLog); sent = $sent })
            }
        }
    }
    $script:ChatqPermitAsked.Clear()
    return [ordered]@{ ticks = @($results) }
}

Register-NvVector -Name 'permit-gate' -About 'A run''s permission requests over a series of ticks (Update-ChatqPermitRequests of src/permit.ps1). input: start, runId, waitMinutes, config (on or off), pushFails, askedBefore (pushes this process made ten minutes before), ticks: each {at (seconds from start), ops, quiet (the gate must say no)}. An op is write (file, and body, a JSON value, or text, as the file holds it), delete (file), tool (id, name: a tool_use the stream showed) or gone (the folder is removed). expect.ticks, one per tick: {acted (a call recorded, a sent.json that came or went, or Open''s keys changed), asking, seen, open (after the tick), lines (the stubs'' calls: push, entry, line, save), sent (each sent.json''s text by its name)}. Rust: permitgate and permittick' -Cases {
    # --- a request is sent, answered ------------------------------------------
    New-NvGateCase 'sent at once, then answered' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 5 -Quiet)
        (New-NvGateTick 30 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ answer = 'allowed' }))))
        (New-NvGateTick 31 -Quiet)
    )
    New-NvGateCase 'sent at once, then refused' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 30 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ answer = 'refused' }))))
        (New-NvGateTick 31 -Quiet)
    )
    New-NvGateCase 'the tool call shown after the request' @(
        (New-NvGateTick 0 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 3 -Quiet)
        (New-NvGateTick 4 @((New-NvGateTool 'tu-r1')))
        (New-NvGateTick 5 -Quiet)
    )
    New-NvGateCase 'no tool call in ten seconds' @(
        (New-NvGateTick 0 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 9 -Quiet)
        (New-NvGateTick 10)
        (New-NvGateTick 11 -Quiet)
    )
    New-NvGateCase 'a tool call of another name' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1' 'Edit'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 1 -Quiet)
    )
    New-NvGateCase 'the permit tool asking for itself' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1' 'mcp__chatqpermit__decide'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ tool = 'mcp__chatqpermit__decide' }))))
        (New-NvGateTick 9 -Quiet)
        (New-NvGateTick 10)
    )
    # --- a request declined --------------------------------------------------
    New-NvGateCase 'a request of another run' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ run = 'run2' }))))
        (New-NvGateTick 1 -Quiet)
    )
    New-NvGateCase 'a request id that is not the file''s' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r9'), (New-NvGateWrite 'r1' (New-NvGateReq 'r9'))))
    )
    New-NvGateCase 'a deadline too far' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1' 900))))
    )
    New-NvGateCase 'a deadline just in range' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1' 630))))
    )
    New-NvGateCase 'no deadline' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ until = $null }))))
    )
    New-NvGateCase 'a digest that does not fit' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ digest = 'forged' }))))
    )
    New-NvGateCase 'the phone cannot be reached' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 1 -Quiet)
    ) @{ pushFails = $true }
    New-NvGateCase 'permissions from the phone are off' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
    ) @{ config = 'off' }
    New-NvGateCase 'the twenty-first push of an hour' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateTool 'tu-r2'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1')), (New-NvGateWrite 'r2' (New-NvGateReq 'r2'))))
        (New-NvGateTick 1 -Quiet)
    ) @{ askedBefore = 19 }
    # --- a request that is withdrawn -----------------------------------------
    New-NvGateCase 'withdrawn before it is sent' @(
        (New-NvGateTick 0 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ withdrawn = $true }))))
        (New-NvGateTick 1 -Quiet)
        (New-NvGateTick 20 -Quiet)
    )
    New-NvGateCase 'withdrawn while it waits for its tool call' @(
        (New-NvGateTick 0 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 4 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ withdrawn = $true }))) -Quiet)
        (New-NvGateTick 12)
        (New-NvGateTick 13 -Quiet)
    )
    New-NvGateCase 'withdrawn after it is sent' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 20 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ withdrawn = $true }))))
        (New-NvGateTick 21 -Quiet)
    )
    New-NvGateCase 'withdrawn and answered' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 20 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ withdrawn = $true; answer = 'allowed' }))))
    )
    # --- an open request that nobody answers ---------------------------------
    New-NvGateCase 'an open request runs out' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1' 120))))
        (New-NvGateTick 119 -Quiet)
        (New-NvGateTick 120 -Quiet)
        (New-NvGateTick 121)
        (New-NvGateTick 122 -Quiet)
    )
    New-NvGateCase 'an open request rewritten and not answered' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 10 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 11 -Quiet)
    )
    New-NvGateCase 'an open request with an empty answer' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 10 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ answer = ''; withdrawn = $false }))))
        (New-NvGateTick 11 -Quiet)
    )
    New-NvGateCase 'an open request whose file is gone' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1' 120))))
        (New-NvGateTick 5 @((New-NvGateDelete 'r1')) -Quiet)
        (New-NvGateTick 6 -Quiet)
        (New-NvGateTick 121)
    )
    New-NvGateCase 'the folder is gone' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1' 120))))
        (New-NvGateTick 5 @((New-NvGateGone)) -Quiet)
        (New-NvGateTick 500 -Quiet)
    )
    New-NvGateCase 'two requests, one answered and one withdrawn together' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateWrite 'r1' (New-NvGateReq 'r1')), (New-NvGateWrite 'r2' (New-NvGateReq 'r2'))))
        (New-NvGateTick 4 -Quiet)
        (New-NvGateTick 5 @((New-NvGateTool 'tu-r2')))
        (New-NvGateTick 30 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1' 600 @{ answer = 'allowed' })), (New-NvGateWrite 'r2' (New-NvGateReq 'r2' 600 @{ withdrawn = $true }))))
        (New-NvGateTick 31 -Quiet)
    )
    # --- files that are not requests -----------------------------------------
    New-NvGateCase 'a file mid-write, then whole' @(
        (New-NvGateTick 0 @((New-NvGateTool 'tu-r1'), (New-NvGateText 'r1.req.json' '{ "v": 1, "rid": "r1"')) -Quiet)
        (New-NvGateTick 1 @((New-NvGateWrite 'r1' (New-NvGateReq 'r1'))))
        (New-NvGateTick 2 -Quiet)
    )
    New-NvGateCase 'files that read as nothing' @(
        (New-NvGateTick 0 @((New-NvGateText 'a.req.json' 'null'), (New-NvGateText 'b.req.json' '0'), (New-NvGateText 'c.req.json' '[]'), (New-NvGateText 'd.req.json' '""'), (New-NvGateText 'e.req.json' 'false'), (New-NvGateText 'f.req.json' '')) -Quiet)
        (New-NvGateTick 20 -Quiet)
    )
    New-NvGateCase 'an empty object is a request that is not this run''s' @(
        (New-NvGateTick 0 @((New-NvGateText 'a.req.json' '{}')))
        (New-NvGateTick 1 -Quiet)
    )
    New-NvGateCase 'other files in the folder' @(
        (New-NvGateTick 0 @((New-NvGateText 'mcp.json' '{}'), (New-NvGateText 'r1.req.json.tmp' '{}'), (New-NvGateText 'r1.sent.json.bak' '{}')) -Quiet)
        (New-NvGateTick 20 -Quiet)
    )
}-Expect {
    param($In, $Name)
    return (Invoke-NvGate $In $Name)
}
