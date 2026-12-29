# tests/sections/old-helpers.ps1: dot-sourced by sandbox.ps1 after the load.
#
# What the PowerShell engine defined and a test still reads: its paths, all
# under the sandbox copy's data/, and the readers and writers the tests make
# and check queue files with. Each body is the engine's own as it was at
# cfb62ea7, under the src/ part named above it. Nothing here is the tool's.

$script:ChatqData = Join-Path $script:ChatRoot 'data'
$script:ChatqQueueDir = Join-Path $script:ChatRoot 'data\queue'
$script:ChatqLogDir = Join-Path $script:ChatRoot 'data\logs'
$script:ChatqConfigPath = Join-Path $script:ChatRoot 'data\config.json'
$script:ChatqStatePath = Join-Path $script:ChatRoot 'data\state.json'
$script:ChatqLockPath = Join-Path $script:ChatRoot 'data\watcher.lock'
$script:ChatqBoardPath = Join-Path $script:ChatRoot 'data\queue.md'
$script:ChatqSeqLockPath = Join-Path $script:ChatRoot 'data\job-numbers.lock'
$script:ChatqRestartPath = Join-Path $script:ChatRoot 'data\restart'
$script:ChatqHeldTitlesPath = Join-Path $script:ChatRoot 'data\held-titles.json'
$script:ChatqReplyPath = Join-Path $script:ChatRoot 'data\replies.json'
$script:ChatArchiveDir = Join-Path $script:ChatRoot 'data\archive'
$script:ChatHostWorkDir = Join-Path $script:ChatRoot 'data\host-work'
$script:ChatOverlayPath = Join-Path $script:ChatRoot 'data\overlay.json'
$script:ChatOverlayStatePath = Join-Path $script:ChatRoot 'data\overlay-state.json'
$script:ChatOverlayLockPath = Join-Path $script:ChatRoot 'data\overlay.lock'
$script:ChatOverlayCmdPath = Join-Path $script:ChatRoot 'data\overlay-cmd'
$script:ChatReloadPath = Join-Path $script:ChatRoot 'data\reload-request'
# the engine made data/ as it went; a test writes there first
$null = New-Item -ItemType Directory -Path $script:ChatqData -Force
$script:ChatqReplyPage = 'https://phal40lax78.github.io/cyberdeck-mk5/reply.html'
$script:ChatqReplyServer = 'https://ntfy.sh'
$script:ChatqModeLadder = @('plan', 'default', 'manual', 'acceptEdits', 'auto', 'dontAsk', 'bypassPermissions')
$script:ChatqKeepMode = 'keep'
$script:ChatqTunnelNameRx = '^[A-Za-z0-9][A-Za-z0-9_-]{0,59}\z'
$script:ChatqJobFile = New-Object 'System.Runtime.CompilerServices.ConditionalWeakTable[object,object]'

# src/queue.ps1
function Get-ChatqJobs {
    # Every file read and parsed each call, each job a new object: of some
    # 40 callers many change what they get, so a cache of parsed jobs would
    # have to hand out copies, and a copy costs what the parse does. 1.2 ms
    # a file in a trial - 24 ms at 20 jobs, 114 at 100 - and the overlay
    # reads it only as a job file changes.
    if (-not (Test-Path -LiteralPath $script:ChatqQueueDir)) { return @() }
    $jobs = foreach ($f in @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter *.json -File -EA SilentlyContinue)) {
        $j = Read-ChatqJson $f.FullName
        if ($j -and $j.id) { $script:ChatqJobFile.Add($j, $f.FullName); $j }
    }
    # The one queue order, which the watcher, the "sends" column, the list and
    # the board all walk: jobs put first (the latest -First ahead), then the
    # continues, then the rest - each oldest first, and by number where two
    # were made within the clock's tick. A continue picks up work the limit
    # cut off, so it never waits behind prompts queued for other chats; the
    # chats Continue all names keep the order it named them in. The continue
    # of a chat a window's restart cut off (rule restart) is a prompt - it
    # says what the restart took (Get-ChatqRestartPrompt) - and goes with
    # the continues all the same. A lane that is waiting is skipped as a
    # whole, so "first" means the front of its own lane.
    # Dates, not strings: pwsh 7 reads the stamps back as [datetime], whose
    # string form does not sort in time order.
    $zero = [datetime]::MinValue
    return @($jobs | Sort-Object @{ Expression = { if ($_.PSObject.Properties['first'] -and $_.first) { 0 } elseif ($_.kind -eq 'continue' -or [string](Get-ChatField $_ 'rule') -eq 'restart') { 1 } else { 2 } } },
        @{ Expression = { $d = if ($_.PSObject.Properties['first']) { ConvertTo-ChatqDate $_.first } else { $null }; if ($d) { $d } else { $zero } }; Descending = $true },
        @{ Expression = { $d = ConvertTo-ChatqDate $_.createdAt; if ($d) { $d } else { $zero } } },
        @{ Expression = { [int]$_.seq } })
}

# src/queue.ps1
function Find-ChatqJob {
    # by the #n shown in lists, or by (a prefix of) the id. A job queued for
    # the same chat in the same second is that id with -2 after it, so a
    # whole id is only ever that job: once it is gone, a prefix match would
    # hand back its sibling, and a skip or a recheck would act on the wrong
    # job. -Exact is for callers that hold a stored id; a ref shaped like a
    # whole id (20260927-101500-ab12, -2 after it or not) is taken exactly
    # too. Prefixes are for what a user types.
    param([string]$Ref, [object[]]$Jobs, [switch]$Exact)
    if (-not $Jobs) { $Jobs = @(Get-ChatqJobs) }
    $r = $Ref.Trim().TrimStart('#')
    if (-not $r) { return $null }
    # a number is reused once nothing is open (New-ChatqSeq): the open job
    # holding it wins over a done one, then the newest
    if (-not $Exact -and $r -match '^\d+$') {
        return @($Jobs | Where-Object { [int]$_.seq -eq [int]$r } |
            Sort-Object @{ Expression = { $_.state -in 'queued', 'running', 'needs-input', 'failed' }; Descending = $true }, @{ Expression = { [string]$_.id }; Descending = $true }) | Select-Object -First 1
    }
    # not $exact: names ignore case, and -Exact is a switch
    $whole = @($Jobs | Where-Object { [string]$_.id -eq $r })
    if ($whole.Count -eq 1) { return $whole[0] }
    if ($Exact -or $r -match '^\d{8}-\d{6}-[0-9A-Za-z]{4}(-\d+)?$') { return $null }
    $hit = @($Jobs | Where-Object { $_.id -like "$r*" })
    if ($hit.Count -eq 1) { return $hit[0] }
    return $null
}

# src/queue.ps1
function Read-ChatqPrompt {
    # the file as it is now - edits made after queueing count
    param($Job)
    $p = Get-ChatqPromptPath $Job
    # a file, not there or not one: a job naming no promptFile names the
    # queue folder itself, and reading that threw - no board for any job
    if (-not (Test-Path -LiteralPath $p -PathType Leaf)) { return $null }
    $t = [System.IO.File]::ReadAllText($p, [System.Text.Encoding]::UTF8)
    return (Remove-ChatqPromptHeader $t)
}

# src/queue.ps1
function Save-ChatqJob {
    # -Existing: only over its file, never making it again - for a copy
    # read before seconds of checks, whose job may have been removed
    # meanwhile. Returns whether it saved, then only.
    param($Job, [switch]$Existing)
    $path = Get-ChatqJobPath $Job
    if ($Existing) { return (Update-ChatqText $path ($Job | ConvertTo-Json -Depth 8)) }
    Save-ChatqJson $path $Job
}

# src/queue.ps1
function Get-ChatqStamp {
    # UTC round-trip, so the strings sort in time order as they are
    (Get-Date).ToUniversalTime().ToString('o')
}

# src/live-chats.ps1
function Get-ChatField {
    # a property that may be missing, read without tripping StrictMode
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $null }
    if ($Object -is [System.Collections.IDictionary]) { return $Object[$Name] }
    $p = $Object.PSObject.Properties[$Name]
    if ($p) { return $p.Value }
    return $null
}

# src/alerts.ps1
function Get-ChatqConfig {
    $c = Read-ChatqJson $script:ChatqConfigPath
    if (-not $c) { $c = [pscustomobject]@{} }
    return $c
}

# src/queue.ps1
function Get-ChatqAutoContinue {
    # 'on', 'ask' or 'off'. Only the word "on" is on: true, as the spec
    # once wrote the switch, reads as ask with anything else - missing or
    # unknown - so nothing written before the automatic mode existed turns
    # it on. $false and "false" are off. -Cfg: config.json already read.
    param($Cfg)
    if ($null -eq $Cfg) { $Cfg = Get-ChatqConfig }
    $v = Get-ChatField $Cfg 'autoContinue'
    if ($v -is [bool]) { if ($v) { return 'ask' } else { return 'off' } }
    $w = ([string]$v).Trim().ToLowerInvariant()
    if ($w -in 'off', 'false') { return 'off' }
    if ($w -eq 'on') { return 'on' }
    return 'ask'
}

# src/queue.ps1
function Read-ChatqJson {
    param([string]$Path)
    for ($try = 1; $try -le 3; $try++) {
        try {
            if (-not (Test-Path -LiteralPath $Path)) { return $null }
            return (Get-Content -LiteralPath $Path -Raw -Encoding UTF8 | ConvertFrom-Json)
        }
        catch { Start-Sleep -Milliseconds 100 }
    }
    return $null
}

# src/overlay-data.ps1
function Read-ChatOverlayState {
    # where the panel sits and how it was left - written by the panel, and by
    # cyberdeck while it is not running. closedSignIn: closed by hand
    # during that sign-in (Set-ChatOverlayClosed). skin: the native panel's
    # Skin menu pick (App::skin_verb), kept through a save made here; no
    # key where none was picked. disguise, disguiseAt: its Panel view, on
    # or off (App::disguise), and since when, kept the same way, no key
    # where the panel wrote none. locked is the WPF panel's (the native panel
    # has no lock and drops it). unmask, unmaskAt: the earlier 0.11.11 build's
    # disguise, kept for the native panel to read as the pack picked
    # (app.read_place) - else a save here would lose the pack under it.
    $s = Read-ChatqJson $script:ChatOverlayStatePath
    $p = { param($n, $d) if ($s -and $s.PSObject.Properties[$n] -and $null -ne $s.$n) { $s.$n } else { $d } }
    $o = [pscustomobject]@{ x = & $p 'x' $null; y = & $p 'y' $null; locked = [bool](& $p 'locked' $true); hidden = [bool](& $p 'hidden' $false)
        collapsed = [bool](& $p 'collapsed' $false); closedSignIn = & $p 'closedSignIn' $null }
    $skin = & $p 'skin' $null
    if ($skin) { Set-ChatqProp $o 'skin' ([string]$skin) }
    $disguise = & $p 'disguise' $null
    if ($null -ne $disguise) {
        Set-ChatqProp $o 'disguise' ([bool]$disguise)
        $at = & $p 'disguiseAt' $null
        if ($null -ne $at) { Set-ChatqProp $o 'disguiseAt' ([int64]$at) }
    }
    $unmask = & $p 'unmask' $null
    if ($unmask) {
        Set-ChatqProp $o 'unmask' ([string]$unmask)
        Set-ChatqProp $o 'unmaskAt' ([int64](& $p 'unmaskAt' 0))
    }
    $o
}

# src/watcher.ps1
function Get-ChatqNativeFile {
    # data/native/<Name>: pending.json, last.json, verified.json, missed.json,
    # fuse.json
    param([string]$Name)
    Join-Path (Join-Path $script:ChatqData 'native') $Name
}

# src/queue.ps1
function ConvertTo-ChatqDate {
    # Untyped on purpose. pwsh 7's ConvertFrom-Json hands ISO timestamps back
    # as [datetime] already (5.1 keeps them strings); a [string] parameter would
    # flatten that to local wall-clock time with no zone, and ToLocalTime would
    # then shift it a second time by the UTC offset.
    param($Text)
    if (-not $Text) { return $null }
    if ($Text -is [datetime]) {
        if ($Text.Kind -eq [System.DateTimeKind]::Utc) { return $Text.ToLocalTime() }
        return $Text
    }
    try {
        return [datetime]::Parse([string]$Text, [System.Globalization.CultureInfo]::InvariantCulture,
            [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
    }
    catch { return $null }
}

# src/queue.ps1
function Get-ChatqAttachments {
    # in the order they were added: a copy is created when it is made, whatever
    # time its original says
    param($Job)
    $d = Get-ChatqAttachDir $Job
    if (-not (Test-Path -LiteralPath $d)) { return @() }
    return @(Get-ChildItem -LiteralPath $d -File -EA SilentlyContinue | Sort-Object CreationTimeUtc, Name)
}

# src/queue.ps1
function Set-ChatqHeldTitleMark {
    # -Title $null drops the chat's mark. Only the newest 200 are kept: a
    # chat held that long ago and never titled since is one nobody runs.
    # Best effort - a lost mark puts back only the prompt's first line.
    param([string]$SessionId, [string]$Title)
    if (-not $SessionId) { return }
    try {
        $o = Read-ChatqJson $script:ChatqHeldTitlesPath
        $map = [ordered]@{}
        if ($o) { foreach ($p in $o.PSObject.Properties) { if ($p.Value -and $p.Value.title) { $map[$p.Name] = $p.Value } } }
        if (-not $Title) {
            if (-not $map.Contains($SessionId)) { return }
            $map.Remove($SessionId)
        }
        else { $map[$SessionId] = [ordered]@{ title = $Title; at = (Get-ChatqStamp) } }
        $keep = [ordered]@{}
        foreach ($k in @($map.Keys | Sort-Object { [string]$map[$_].at } -Descending | Select-Object -First 200)) { $keep[$k] = $map[$k] }
        if (-not $keep.Count) { Remove-Item -LiteralPath $script:ChatqHeldTitlesPath -Force -EA SilentlyContinue; return }
        New-ChatqDir $script:ChatqData
        Save-ChatqJson $script:ChatqHeldTitlesPath $keep
    }
    catch {}
}

# src/phone.ps1
function Get-ChatqReplyConfig {
    <#
    config.json's reply block with its secrets opened and its defaults filled
    in. Paired when the phone's key reads back as 32 bytes: a key DPAPI
    cannot open - config.json copied from another user or machine - means
    not paired, not a crash on every alert. On (worth polling) when switched
    on, with a topic, and either paired or a pairing waiting for the phone;
    Links (alerts carry a reply link) only when on and paired. Chosen: reply.on
    exists, true or false - replies were picked one way or the other. Chosen
    false (no reply block, or none with an 'on') is what a first setup looks
    like.
    #>
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $rp = if ($Cfg.PSObject.Properties['reply'] -and $Cfg.reply) { $Cfg.reply } else { [pscustomobject]@{} }
    $has = { param($n) [bool]($rp.PSObject.Properties[$n] -and $null -ne $rp.$n) }
    $topic = if (& $has 'topic') { Unprotect-ChatqSecret $rp.topic } else { $null }
    $key = if (& $has 'key') { Unprotect-ChatqSecret $rp.key } else { $null }
    $master = if ($key) { ConvertFrom-ChatqB64Url $key } else { $null }
    $server = if ((& $has 'server') -and $rp.server) { ([string]$rp.server).TrimEnd('/') } else { $script:ChatqReplyServer }
    $page = if ((& $has 'page') -and $rp.page) { [string]$rp.page } else { $script:ChatqReplyPage }
    # reply.relay: the address the phone's page talks to instead of Server (a
    # relay in front of ntfy.sh): the pairing link carries it, and what goes to
    # the phone is kept there first (Send-ChatqDown, src/phone-down.ps1). Read as
    # the page's serverOf does: https, no userinfo, query or hash, no final
    # slash. A value that fails that is ignored, with no word said.
    $relay = if (& $has 'relay') { ConvertTo-ChatqRelayUrl $rp.relay } else { $null }
    # Keep: where it is kept, which is only where the phone looks. reply.pairedRelay
    # is the relay the pairing link carried ('' none), and one that is not
    # reply.relay means the phone has not heard of this one: ntfy.sh, as before,
    # until it pairs again. A pairing with no note of it is taken to be the relay's
    $keep = if ($relay -and (& $has 'pairedRelay') -and [string](ConvertTo-ChatqRelayUrl $rp.pairedRelay) -cne $relay) { $null } else { $relay }
    $hours = Get-ChatqReplyHours $Cfg
    $wanted = (& $has 'on') -and $rp.on -eq $true
    $paired = [bool]($null -ne $master -and $master.Length -eq 32)
    $pairId = $null
    $pairUntil = $null
    if ((& $has 'pairing') -and $rp.pairing.id) {
        $x = ConvertTo-ChatqDate $rp.pairing.expires
        if ($x -and $x -gt (Get-Date)) { $pairId = [string]$rp.pairing.id; $pairUntil = $x }
    }
    # a mode on the ladder caps; unset, or keep, keeps the chat's own. A
    # hand edit's case and spaces are forgiven, for keep and a mode alike.
    # A word not on the ladder is taken as the strictest step that still
    # lets an edit through, acceptEdits, rather than as no cap at all
    $mm = if ((& $has 'maxMode') -and $rp.maxMode) { ([string]$rp.maxMode).Trim() } else { '' }
    $onLadder = @($script:ChatqModeLadder | Where-Object { $_ -eq $mm })[0]
    $maxMode = if (-not $mm -or $mm -eq $script:ChatqKeepMode) { $script:ChatqKeepMode } elseif ($onLadder) { [string]$onLadder } else { 'acceptEdits' }
    $on = [bool]($wanted -and $topic -and ($paired -or $pairUntil))
    # reply.trustJoin: a pairing push that went through Join alone pairs its
    # first answer (reply.pairing.joinOnly, written once it went out). Read
    # live, so switching it off mid-pairing goes back to the code at once.
    $trustJoin = [bool]((& $has 'trustJoin') -and $rp.trustJoin -eq $true)
    $pairTrusted = [bool]($pairId -and $trustJoin -and $rp.pairing.PSObject.Properties['joinOnly'] -and $rp.pairing.joinOnly -eq $true)
    # a pairing shown as a QR code (chatnotify -Pair -Qr), not sent as a push
    $pairQr = [bool]($pairId -and $rp.pairing.PSObject.Properties['qr'] -and $rp.pairing.qr -eq $true)
    # the PC -> phone channel's settings (src/phone-down.ps1)
    $ds = Get-ChatqDownSettings $rp $master
    [pscustomobject]@{
        On = $on; Wanted = [bool]$wanted; Chosen = [bool](& $has 'on'); Ready = [bool]$topic; Paired = $paired; Links = [bool]($on -and $paired)
        Topic = $topic; Key = $key; Master = $master; Server = $server; Relay = $relay; Keep = $keep; Page = $page; Hours = $hours
        Phone = $(if (& $has 'phone') { [string]$rp.phone } else { $null })
        PairedAt = $(if (& $has 'pairedAt') { ConvertTo-ChatqDate $rp.pairedAt } else { $null })
        PairId = $pairId; PairUntil = $pairUntil; MaxMode = $maxMode
        TrustJoin = $trustJoin; PairTrusted = $pairTrusted; PairQr = $pairQr
        Full = $ds.Full; FullMax = $ds.FullMax; Compose = $ds.Compose; NewMode = $ds.NewMode; Listen = $ds.Listen; DownPerDay = $ds.DownPerDay; DownTopic = $ds.DownTopic
        Tunnel = $ds.Tunnel
    }
}

# src/queue.ps1
function Get-ChatqPromptPath {
    param($Job)
    Join-Path $script:ChatqQueueDir $Job.promptFile
}

# src/queue.ps1
function Remove-ChatqPromptHeader {
    param([string]$Text)
    if (-not $Text) { return '' }
    $t = $Text.TrimStart([char]0xFEFF)
    $t = [regex]::Replace($t, '^\s*<!--\s*chatq:.*?-->', '', [System.Text.RegularExpressions.RegexOptions]::Singleline)
    return $t.Trim()
}

# src/queue.ps1
function Get-ChatqJobPath {
    # the file the job was read from; a job made here, or copied, has none
    # yet and gets <id>.json
    param($Job)
    $path = $null
    $null = $script:ChatqJobFile.TryGetValue($Job, [ref]$path)
    if ($path) { return [string]$path }
    return (Join-Path $script:ChatqQueueDir "$($Job.id).json")
}

# src/queue.ps1
function Update-ChatqText {
    # Save-ChatqText over a file that must still be there: File.Replace
    # alone, never the Move, so a file deleted meanwhile stays deleted -
    # $false then, and the copy aside dropped. A reader holding it open is
    # waited out, as there.
    param([string]$Path, [string]$Text)
    $tmp = "$Path.tmp"
    $enc = New-Object System.Text.UTF8Encoding $false
    for ($try = 1; $try -le 5; $try++) {
        try {
            [System.IO.File]::WriteAllText($tmp, $Text, $enc)
            [System.IO.File]::Replace($tmp, $Path, [NullString]::Value)
            return $true
        }
        catch {
            if (-not (Test-Path -LiteralPath $Path)) { Remove-Item -LiteralPath $tmp -Force -EA SilentlyContinue; return $false }
            if ($try -eq 5) { throw }
            Start-Sleep -Milliseconds (100 * $try)
        }
    }
}

# src/queue.ps1
function Save-ChatqJson {
    param([string]$Path, $Object, [switch]$Private)
    Save-ChatqText $Path ($Object | ConvertTo-Json -Depth 8) -Private:$Private
}

# src/alerts.ps1
function Set-ChatqProp {
    # ConvertFrom-Json objects only take assignment to properties they have
    param($Object, [string]$Name, $Value)
    if ($Object.PSObject.Properties[$Name]) { $Object.$Name = $Value }
    else { $Object | Add-Member -NotePropertyName $Name -NotePropertyValue $Value -Force }
}

# src/queue.ps1
function Get-ChatqAttachDir {
    param($Job)
    Join-Path $script:ChatqQueueDir $Job.id
}

# src/queue.ps1
function New-ChatqDir {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { New-Item -ItemType Directory -Path $Path -Force | Out-Null }
}

# src/alerts.ps1
function Unprotect-ChatqSecret {
    param($Secret)
    if (-not $Secret -or -not $Secret.value) { return $null }
    if (-not $Secret.protected) { return [string]$Secret.value }
    try {
        $ss = ConvertTo-SecureString ([string]$Secret.value)
        $b = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($ss)
        try { return [Runtime.InteropServices.Marshal]::PtrToStringBSTR($b) }
        finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($b) }
    }
    catch { return $null }
}

# src/phone.ps1
function ConvertFrom-ChatqB64Url {
    # the bytes, or $null for anything that is not base64url
    param([string]$Text)
    if ($null -eq $Text -or $Text -cnotmatch '^[A-Za-z0-9_-]*$') { return $null }
    $s = $Text.Replace('-', '+').Replace('_', '/')
    switch ($s.Length % 4) {
        1 { return $null }
        2 { $s += '==' }
        3 { $s += '=' }
    }
    try { return , [Convert]::FromBase64String($s) } catch { return $null }
}

# src/phone.ps1
function ConvertTo-ChatqRelayUrl {
    # the one rule for reply.relay, read and written alike (as the page's
    # serverOf): https, no userinfo, query or hash, no final slash. The clean
    # address, or $null for anything else.
    param($Value)
    $s = ([string]$Value).Trim()
    $ru = $null
    if ([Uri]::TryCreate($s, 'Absolute', [ref]$ru) -and $ru.Scheme -eq 'https' -and -not $ru.UserInfo -and
        $ru.Query -eq '' -and $ru.Fragment -eq '' -and $s -notmatch '[?#]') {
        return $ru.GetLeftPart('Authority') + $ru.AbsolutePath.TrimEnd('/')
    }
    return $null
}

# src/phone.ps1
function Get-ChatqReplyHours {
    # reply.hours, or 12 - read without opening any secret, for every save
    param($Cfg)
    try {
        if (-not $Cfg) { $Cfg = Get-ChatqConfig }
        $rp = if ($Cfg.PSObject.Properties['reply']) { $Cfg.reply } else { $null }
        if ($rp -and $rp.PSObject.Properties['hours'] -and ($rp.hours -as [double]) -gt 0) { return [double]$rp.hours }
    }
    catch {}
    return 12
}

# src/phone-down.ps1
function Get-ChatqDownSettings {
    <#
    config.json's reply block, the part the down channel reads, with its
    defaults: Full (the whole answer with done, needs input, failed and
    limited alerts, on), FullMax (30000 characters, 2000 to 200000), Compose (the
    phone may list chats, queue to any and start new ones, on), NewMode (a
    chat the phone starts runs in this, then capped - default), Listen
    (alerts, or always), DownPerDay (150 whole answers a day) and Tunnel
    (this PC's VS Code Remote Tunnel name for the board's Open in VS Code
    link, '' for none or a name that is not one). -Master
    is the phone's key, for the down topic. Get-ChatqReplyConfig hands these
    on as its own fields.
    #>
    param($Reply, [byte[]]$Master)
    $has = { param($n) [bool]($Reply -and $Reply.PSObject.Properties[$n] -and $null -ne $Reply.$n -and '' -ne $Reply.$n) }
    $max = 30000
    if ((& $has 'fullMax') -and ($Reply.fullMax -as [int]) -ge 2000 -and ($Reply.fullMax -as [int]) -le 200000) { $max = [int]$Reply.fullMax }
    $day = 150
    if ((& $has 'downPerDay') -and ($Reply.downPerDay -as [int]) -ge 1) { $day = [Math]::Min(200, [int]$Reply.downPerDay) }
    $newMode = if ((& $has 'newMode') -and ([string]$Reply.newMode) -cin $script:ChatqModeLadder) { [string]$Reply.newMode } else { 'default' }
    [pscustomobject]@{
        Full = -not ((& $has 'full') -and $Reply.full -eq $false)
        FullMax = $max
        Compose = -not ((& $has 'compose') -and $Reply.compose -eq $false)
        NewMode = $newMode
        Listen = $(if ((& $has 'listen') -and [string]$Reply.listen -eq 'always') { 'always' } else { 'alerts' })
        DownPerDay = $day
        DownTopic = (Get-ChatqDownTopic $Master)
        Tunnel = $(if ((& $has 'tunnel') -and ([string]$Reply.tunnel) -cmatch $script:ChatqTunnelNameRx) { [string]$Reply.tunnel } else { '' })
    }
}

# src/queue.ps1
function Save-ChatqText {
    # UTF-8 without a BOM, written aside and swapped in, so a reader - the
    # watcher, the board preview - never sees half a file. -Private, for a
    # file that holds a key or a topic: off Windows the copy aside is made the
    # owner's alone before a byte goes in (fsx::save_private, chatq-core)
    param([string]$Path, [string]$Text, [switch]$Private)
    New-ChatqDir (Split-Path $Path -Parent)
    $tmp = "$Path.tmp"
    $enc = New-Object System.Text.UTF8Encoding $false
    for ($try = 1; $try -le 5; $try++) {
        try {
            if ($Private -and -not $script:ChatqIsWindows) {
                if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force }
                [System.IO.File]::Create($tmp).Dispose()
                try { & chmod 600 $tmp } catch {}
            }
            [System.IO.File]::WriteAllText($tmp, $Text, $enc)
            # [NullString]::Value, not $null: PowerShell hands $null to a .NET
            # string parameter as "", and "" is not a legal backup path
            if (Test-Path -LiteralPath $Path) { [System.IO.File]::Replace($tmp, $Path, [NullString]::Value) }
            else { [System.IO.File]::Move($tmp, $Path) }
            return
        }
        catch {
            if ($try -eq 5) { throw }
            Start-Sleep -Milliseconds (100 * $try)
        }
    }
}

# src/phone-down.ps1
function Get-ChatqDownTopic {
    # the down topic of the phone's key D, or $null with no key
    param([byte[]]$Master)
    if ($null -eq $Master -or $Master.Length -ne 32) { return $null }
    $h = Get-ChatqHmac $Master ((New-Object System.Text.UTF8Encoding $false).GetBytes('chatq-down-topic'))
    $abc = 'abcdefghijklmnopqrstuvwxyz234567'
    return 'chatq-' + (-join @(for ($i = 0; $i -lt 24; $i++) { $abc[$h[$i] % 32] }))
}

# src/phone.ps1
function Get-ChatqHmac {
    param([byte[]]$Key, [byte[]]$Data)
    $h = [System.Security.Cryptography.HMACSHA256]::new($Key)
    try { return , $h.ComputeHash($Data) } finally { $h.Dispose() }
}
