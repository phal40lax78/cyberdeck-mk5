# tests/vectors/reply-register.ps1: native/vectors/reply-register.json, an
# alert that can be answered, registered:
# New-ChatqReplyAlert (src/phone.ps1) over a config.json and a data/
# replies.json, with the random bytes it draws fixed - the alert's name,
# then the card's IV - and the answer what it returns and the file it leaves;
# Get-ChatqReplyLink on its own; and Open-ChatqReplyWindow. The phone page
# reads the link, PowerShell and the overlay read the registry.
# native/crates/chatq-send/tests/reply_register_vectors.rs checks
# chatq_send::reply against it. Update-ChatqReplyFull, the whole answer's half of the
# registration, comes with send-down (it sends the answer first).
#
# The link is where the editions differ (5.1's EscapeDataString keeps !*'()),
# so those answers are by edition. A transcript the case names is written
# into its data/ and the job's path points at it: the file's own path goes
# into the answer as <data>.

function Get-NvRegisterKey {
    # a phone's key as config.json keeps it: bytes 0 to 31 in base64url
    return 'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8'
}

function New-NvRegisterConfig {
    # a reply block switched on, topic and key stored as Protect-ChatqSecret
    # stores them off Windows; $Set's fields over those, a $null value drops
    param([System.Collections.IDictionary]$Set)
    $rp = [ordered]@{
        on = $true
        topic = [ordered]@{ value = 'topic-one'; protected = $false }
        key = [ordered]@{ value = (Get-NvRegisterKey); protected = $false }
    }
    if ($Set) {
        foreach ($k in @($Set.Keys)) {
            if ($null -eq $Set[$k]) { $rp.Remove($k) } else { $rp[$k] = $Set[$k] }
        }
    }
    return [ordered]@{ reply = $rp }
}

function New-NvRegisterJob {
    # a finished chat job: $Set's fields over those, a $null value drops
    param([System.Collections.IDictionary]$Set)
    $j = [ordered]@{
        id = 'j-0001'; seq = 3; sessionId = 's-0001'; provider = 'claude'; title = 'fix the build'
        state = 'done'; attempts = 2; endedAt = '2026-10-15T11:00:00.0000000Z'; cwd = 'C:\work\proj'
    }
    if ($Set) {
        foreach ($k in @($Set.Keys)) {
            if ($null -eq $Set[$k]) { $j.Remove($k) } else { $j[$k] = $Set[$k] }
        }
    }
    return $j
}

function New-NvRegisterCase {
    # one case: KST, now 12:00Z, random the alert's name then the card's IV,
    # $More's keys over those
    param([string]$Name, [string]$Op, [System.Collections.IDictionary]$More)
    $in = [ordered]@{ op = $Op; utcOffsetMinutes = 540; now = '2026-10-15T12:00:00Z' }
    if ($Op -eq 'new') { $in['random'] = '00011f20215fff80c8e0a0a1a2a3a4a5a6a7a8a9aaabacadaeaf' }
    $in['config'] = New-NvRegisterConfig
    $in['file'] = $null
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return [ordered]@{ name = $Name; input = $in }
}

function Get-NvRegisterFile {
    # replies.json as the answer: parsed, or its text where it does not
    # parse; each alert's path with the data/ folder as <data>
    param([string]$Path, [string]$Data)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    $text = [IO.File]::ReadAllText($Path, $script:NvUtf8)
    try { $f = Read-NvJson $text } catch { return [ordered]@{ raw = $text } }
    $fwd = $Data -replace '\\', '/'
    if ($f.PSObject.Properties['alerts'] -and $f.alerts) {
        foreach ($a in @($f.alerts.PSObject.Properties)) {
            $p = $a.Value.PSObject.Properties['path']
            if ($p -and $p.Value -is [string] -and $p.Value.StartsWith($fwd, [StringComparison]::OrdinalIgnoreCase)) { $a.Value.path = '<data>' + $p.Value.Substring($fwd.Length) }
        }
    }
    return $f
}

Register-NvVector -Name 'reply-register' -About ('An alert that can be answered, registered: New-ChatqReplyAlert (src/phone.ps1) over config.json ' +
    'and data/replies.json with the random bytes it draws fixed (random, hex: the alert''s name, then the card''s IV) - its answer (aid, ' +
    'link, usageKind, card, status; null where replies are off, no phone is paired or the registry cannot be written) and the file ' +
    'left - Get-ChatqReplyLink alone (op link) and Open-ChatqReplyWindow (op window, a since a minute before the real clock written ' +
    'now-60). Each case is KST at now. transcript {kind file|dir|missing, bytes} makes the chat file data/chat.jsonl the job''s path, ' +
    'shown as <data>/chat.jsonl. The link is by edition where its text holds !*''(): 5.1 keeps them.') -Cases {
    $ko = U '\uD55C\uAE00'
    $emoji = U '\uD83D\uDE00'
    $file = [ordered]@{ kind = 'file'; bytes = 1200 }
    $perm = [ordered]@{ run = 'r-1'; rid = 'q-1'; digest = 'abc'; until = '2026-10-15T12:30:00.0000000Z'; state = 'pending'; tool = 'Bash'; toolUseId = 'tu-1'; asked = '2026-10-15T12:00:00.0000000Z'; answeredAt = $null }
    $card = '{"v":1,"t":"Bash","w":"git status","d":"","f":"proj","c":"docs","n":3,"h":"Ab3_Ab3_Ab3_Ab3_Ab3_Ab","u":1790000000000}'
    $reg = {
        param([string]$Name, $Job, $More)
        $m = [ordered]@{ event = 'done'; job = $Job }
        if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }
        New-NvRegisterCase $Name 'new' $m
    }

    # --- the entry, from the job
    & $reg 'a done alert for a chat, its transcript 1200 bytes long' (New-NvRegisterJob) ([ordered]@{ transcript = $file })
    & $reg 'a failed alert for a job with no chat' (New-NvRegisterJob ([ordered]@{ sessionId = $null; provider = 'codex'; state = 'failed'; seq = 5 })) ([ordered]@{ event = 'failed' })
    & $reg 'no job' $null ([ordered]@{ event = 'test' })
    & $reg 'a chat of its own: no job id, live' ([ordered]@{ sessionId = 's-live'; provider = 'claude'; title = 'a live chat'; cwd = 'C:\work\proj'; live = $true }) ([ordered]@{ event = 'needs input'; transcript = $file })
    & $reg 'a chat with its config dir' (New-NvRegisterJob ([ordered]@{ home = 'C:\Users\x\.claude-b' })) ([ordered]@{ transcript = $file })
    & $reg 'a chat with an empty home' (New-NvRegisterJob ([ordered]@{ home = '' })) $null
    & $reg 'a seq written as text' (New-NvRegisterJob ([ordered]@{ seq = '7' })) $null
    & $reg 'a seq of 0 is none' (New-NvRegisterJob ([ordered]@{ seq = 0 })) $null
    & $reg 'a seq of 2.5 rounds to even' (New-NvRegisterJob ([ordered]@{ seq = 2.5 })) $null
    & $reg 'a seq of 3.5 rounds to even' (New-NvRegisterJob ([ordered]@{ seq = 3.5 })) $null
    & $reg 'a seq that is no number is no registration' (New-NvRegisterJob ([ordered]@{ seq = 'abc' })) $null
    & $reg 'attempts as a list is no registration' (New-NvRegisterJob ([ordered]@{ attempts = @(1, 2) })) $null
    & $reg 'attempts as text' (New-NvRegisterJob ([ordered]@{ attempts = '4' })) $null
    & $reg 'no attempts, no end: a queued job' (New-NvRegisterJob ([ordered]@{ attempts = $null; endedAt = $null; state = 'queued' })) $null
    & $reg 'an end time with an offset and milliseconds' (New-NvRegisterJob ([ordered]@{ endedAt = '2026-10-15T20:30:15.1239999+09:00' })) $null
    & $reg 'an end time that is no date' (New-NvRegisterJob ([ordered]@{ endedAt = 'later' })) $null
    & $reg 'a title in Hangul and an emoji' (New-NvRegisterJob ([ordered]@{ title = "$ko $emoji" })) $null
    & $reg 'a title of 61 characters is cut to 60 and marked' (New-NvRegisterJob ([ordered]@{ title = ('x' * 61) })) $null
    & $reg 'a title of 60 characters is not cut' (New-NvRegisterJob ([ordered]@{ title = ('x' * 60) })) $null
    & $reg 'a title cut inside an emoji drops the emoji' (New-NvRegisterJob ([ordered]@{ title = (('x' * 58) + $emoji + 'yy') })) $null
    & $reg 'a title with a space where it is cut' (New-NvRegisterJob ([ordered]@{ title = (('x' * 57) + '   ' + 'yyyy') })) $null
    & $reg 'a title with the marks 5.1 leaves alone' (New-NvRegisterJob ([ordered]@{ title = "fix (the) build! it's *done*" })) $null
    & $reg 'a title with & = # and a percent' (New-NvRegisterJob ([ordered]@{ title = 'a&b=c#d 100%' })) $null
    & $reg 'no title' (New-NvRegisterJob ([ordered]@{ title = $null })) $null

    # --- the transcript's length, and when it is not taken
    & $reg 'a transcript that is not there' (New-NvRegisterJob) ([ordered]@{ transcript = [ordered]@{ kind = 'missing' } })
    & $reg 'a transcript that is a folder' (New-NvRegisterJob) ([ordered]@{ transcript = [ordered]@{ kind = 'dir' } })
    & $reg 'an empty transcript' (New-NvRegisterJob) ([ordered]@{ transcript = [ordered]@{ kind = 'file'; bytes = 0 } })
    & $reg 'words older than the push: seen, and no length' (New-NvRegisterJob) ([ordered]@{ transcript = $file; seenAt = '2026-10-15T11:30:00.0000000Z' })
    & $reg 'seen at the push itself: the length' (New-NvRegisterJob) ([ordered]@{ transcript = $file; seenAt = '2026-10-15T12:00:00.0000000Z' })
    & $reg 'seen after the push: the length' (New-NvRegisterJob) ([ordered]@{ transcript = $file; seenAt = '2026-10-15T12:05:00.0000000Z' })
    & $reg 'seen written in another zone' (New-NvRegisterJob) ([ordered]@{ transcript = $file; seenAt = '2026-10-15T20:30:00.0000000+09:00' })

    # --- what the alert is
    & $reg 'a usage alert about a reset coming' $null ([ordered]@{ event = 'usage'; usageKind = 'soon'; status = '5h 42% resets 14:00' })
    & $reg 'a usage alert about a reset that came' (New-NvRegisterJob ([ordered]@{ state = 'queued'; attempts = 0; endedAt = $null })) ([ordered]@{ event = 'usage'; usageKind = 'reset' })
    & $reg 'a usage kind in capitals' $null ([ordered]@{ event = 'usage'; usageKind = 'SOON' })
    & $reg 'a footer with a middle dot and a percent' (New-NvRegisterJob) ([ordered]@{ status = ('5h 42% ' + (U '\u00B7') + ' 2 chats at work') })
    & $reg 'an event with a space' (New-NvRegisterJob) ([ordered]@{ event = 'needs input' })
    & $reg 'a permission request: card and permit' (New-NvRegisterJob) ([ordered]@{ event = 'permission'; card = $card; permit = $perm; usageKind = $null })
    & $reg 'a card in Hangul' $null ([ordered]@{ event = 'permission'; card = ('{"v":1,"t":"Bash","w":"echo ' + $ko + '","u":1790000000000}') })
    & $reg 'a permit with no card' $null ([ordered]@{ event = 'permission'; permit = $perm })

    # --- the config
    $cfg = { param($Set) New-NvRegisterConfig $Set }
    & $reg 'replies off' (New-NvRegisterJob) ([ordered]@{ config = (& $cfg ([ordered]@{ on = $false })) })
    & $reg 'no reply block' (New-NvRegisterJob) ([ordered]@{ config = [ordered]@{} })
    & $reg 'no phone paired: no key' (New-NvRegisterJob) ([ordered]@{ config = (& $cfg ([ordered]@{ key = $null })) })
    & $reg 'no topic' (New-NvRegisterJob) ([ordered]@{ config = (& $cfg ([ordered]@{ topic = $null })) })
    & $reg 'reply hours 1.5' (New-NvRegisterJob) ([ordered]@{ config = (& $cfg ([ordered]@{ hours = 1.5 })) })
    & $reg 'reply hours 36' (New-NvRegisterJob) ([ordered]@{ config = (& $cfg ([ordered]@{ hours = 36 })) })
    & $reg 'a page of its own' (New-NvRegisterJob) ([ordered]@{ config = (& $cfg ([ordered]@{ page = 'https://pages.example/chatq/reply.html' })) })

    # --- the registry it is written into
    $old = [ordered]@{ at = '2026-10-15T09:00:00.0000000Z'; expires = '2026-10-15T11:00:00.0000000Z'; event = 'done'; jobId = 'j-old'; seq = 1; sessionId = $null; provider = 'claude'; title = 'old'; uses = 0; path = $null; cwd = $null }
    $keep = [ordered]@{ at = '2026-10-15T10:00:00.0000000Z'; expires = '2026-10-15T22:00:00.0000000Z'; event = 'failed'; jobId = 'j-keep'; seq = 2; sessionId = 's-2'; provider = 'codex'; title = 'kept'; uses = 1; path = 'C:\t.jsonl'; cwd = 'C:\w'; home = $null; mark = '1|failed|1'; len = 5 }
    & $reg 'an old alert goes, a live one stays, a window is kept' (New-NvRegisterJob) ([ordered]@{ file = [ordered]@{ json = [ordered]@{ openUntil = '2026-10-15T20:00:00.0000000Z'; since = 1760529600; lastId = 'm-9'; alerts = [ordered]@{ oldaid = $old; keepaid = $keep } } } })
    & $reg 'a registry of the same name in capitals is replaced' (New-NvRegisterJob) ([ordered]@{ file = [ordered]@{ json = [ordered]@{ alerts = [ordered]@{ ABCDEFGHIJ = $keep } } } })
    & $reg 'a registry that is not JSON is left as it is' (New-NvRegisterJob) ([ordered]@{ file = [ordered]@{ text = '{not json' } })
    & $reg 'a registry that is empty' (New-NvRegisterJob) ([ordered]@{ file = [ordered]@{ text = '' } })

    # --- the link alone
    $lk = { param([string]$Name, $Job, $More) $m = [ordered]@{ aid = 'abcdefghij'; event = 'done'; job = $Job }; if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }; New-NvRegisterCase $Name 'link' $m }
    & $lk 'a link for a chat' (New-NvRegisterJob) $null
    & $lk 'a link for a job with no chat: x=1' (New-NvRegisterJob ([ordered]@{ sessionId = $null })) $null
    & $lk 'a link for no job' $null ([ordered]@{ event = 'test' })
    & $lk 'a link, the whole answer went at a time' (New-NvRegisterJob) ([ordered]@{ full = $true; at = 1790000000 })
    & $lk 'a link, the whole answer went, no time' (New-NvRegisterJob) ([ordered]@{ full = $true; at = 0 })
    & $lk 'a link, a time but no whole answer' (New-NvRegisterJob) ([ordered]@{ at = 1790000000 })
    & $lk 'a link for a usage alert about a reset coming' $null ([ordered]@{ event = 'usage'; usageKind = 'soon' })
    & $lk 'a link for a usage alert about a reset that came' $null ([ordered]@{ event = 'usage'; usageKind = 'reset' })
    & $lk 'a link with a card and a footer' (New-NvRegisterJob) ([ordered]@{ card = 'chatq1c.abcdefghij.AAAA.BBBB.CCCC'; status = 'a b' })
    & $lk 'a link whose name is not ten letters of a-z2-7: no i=' (New-NvRegisterJob) ([ordered]@{ aid = 'ABCDEFGHIJ' })
    & $lk 'a link whose name has a final line feed: no i=' (New-NvRegisterJob) ([ordered]@{ aid = "abcdefghij`n" })
    & $lk 'a link with no phone key: no i=' (New-NvRegisterJob) ([ordered]@{ config = (New-NvRegisterConfig ([ordered]@{ key = $null })) })
    & $lk 'a link, Hangul in the title and the footer' (New-NvRegisterJob ([ordered]@{ title = "$ko $ko $emoji" })) ([ordered]@{ status = "$ko 42%" })
    & $lk 'a link, a seq and provider that are numbers and text' (New-NvRegisterJob ([ordered]@{ seq = 12; provider = 'codex'; state = 'running' })) $null

    # --- the window
    $wn = { param([string]$Name, $File, $More) $m = [ordered]@{ file = $File }; if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }; New-NvRegisterCase $Name 'window' $m }
    & $wn 'a window opened, no file' $null $null
    & $wn 'a window opened, one open that ends sooner' ([ordered]@{ json = [ordered]@{ openUntil = '2026-10-15T13:00:00.0000000Z'; since = 1760529600; lastId = 'm-41' } }) $null
    & $wn 'a window opened, one open that ends later' ([ordered]@{ json = [ordered]@{ openUntil = '2026-10-17T00:00:00.0000000Z'; since = 1760529600; lastId = 'm-41' } }) $null
    & $wn 'a window opened, one that ended an hour ago' ([ordered]@{ json = [ordered]@{ openUntil = '2026-10-15T11:00:00.0000000Z'; since = 1760529600; lastId = 'm-41' } }) $null
    & $wn 'a window opened for an hour and a half' $null ([ordered]@{ config = (New-NvRegisterConfig ([ordered]@{ hours = 1.5 })) })
    & $wn 'a window opened, an alert in the file stays' ([ordered]@{ json = [ordered]@{ alerts = [ordered]@{ keepaid = $keep } } }) $null
    & $wn 'a window opened, the file not JSON' ([ordered]@{ text = '{not json' }) $null
} -Expect {
    param($In, $Name)
    $rgData = Enter-NvData $Name
    [IO.File]::WriteAllText($script:ChatqConfigPath, (ConvertTo-NvJson $In.config -Compress), $script:NvUtf8)
    if ($null -ne $In.file) {
        # as text: an empty one is no bytes, which WriteAllBytes does not take
        $rgText = if (Get-NvHas $In.file 'text') { [string]$In.file.text } else { ConvertTo-NvJson $In.file.json -Compress }
        [IO.File]::WriteAllText($script:ChatqReplyPath, $rgText, $script:NvUtf8)
    }
    # a copy: the engine compares the case's input after it ran
    $rgJob = if ($null -ne $In.job) { $In.job.PSObject.Copy() } else { $null }
    if (Get-NvHas $In 'transcript') {
        $rgPath = (Join-Path $rgData 'chat.jsonl') -replace '\\', '/'
        switch ([string]$In.transcript.kind) {
            'file' { [IO.File]::WriteAllBytes($rgPath, [byte[]](@(0x78) * [int]$In.transcript.bytes)) }
            'dir' { $null = New-Item -ItemType Directory -Path $rgPath -Force }
        }
        $rgJob | Add-Member -NotePropertyName path -NotePropertyValue $rgPath -Force
    }
    # tool code asks New-ChatqRandomBytes: this one's in this scope, which
    # that function's call finds before the tool's
    $rgRnd = if (Get-NvHas $In 'random') { ConvertFrom-NvHex ([string]$In.random) } else { [byte[]]@() }
    $rgBox = @{ Pos = 0 }
    function New-ChatqRandomBytes {
        param([int]$Count)
        $b = [byte[]]$rgRnd[$rgBox.Pos..($rgBox.Pos + $Count - 1)]
        $rgBox.Pos += $Count
        return , $b
    }
    $rgAns = [ordered]@{}
    Use-NvTimeZone 'Korea Standard Time' {
        Use-NvCulture 'en-US' {
            Use-NvClock ([string]$In.now) {
                $rgRc = Get-ChatqReplyConfig
                switch ([string]$In.op) {
                    'new' {
                        $rgArgs = @{ Event = [string]$In.event; Job = $rgJob; Rc = $rgRc }
                        if ($In.PSObject.Properties['usageKind'] -and $In.usageKind) { $rgArgs['UsageKind'] = [string]$In.usageKind }
                        if ($In.PSObject.Properties['card'] -and $In.card) { $rgArgs['Card'] = [string]$In.card }
                        if ($In.PSObject.Properties['status'] -and $In.status) { $rgArgs['Status'] = [string]$In.status }
                        if ($In.PSObject.Properties['seenAt'] -and $In.seenAt) { $rgArgs['SeenAt'] = [string]$In.seenAt }
                        if ($In.PSObject.Properties['permit'] -and $In.permit) {
                            $rgPermit = @{}
                            foreach ($p in $In.permit.PSObject.Properties) { $rgPermit[$p.Name] = $p.Value }
                            $rgArgs['Permit'] = $rgPermit
                        }
                        # a throw out of the function (a seq no number) leaves what Send-ChatqAlert's catch does: no link
                        try { $rgR = New-ChatqReplyAlert @rgArgs } catch { $rgR = $null }
                        $rgAns['returned'] = if ($null -eq $rgR) { $null } else {
                            [ordered]@{ aid = $rgR.Aid; link = $rgR.Link; usageKind = $(if ($rgR.UsageKind) { [string]$rgR.UsageKind } else { $null }); card = [string]$rgR.Card; status = $(if ($rgR.Status) { [string]$rgR.Status } else { $null }) }
                        }
                    }
                    'link' {
                        $rgArgs = @{ UsageKind = $(if ($In.PSObject.Properties['usageKind'] -and $In.usageKind) { [string]$In.usageKind } else { '' })
                            Card = $(if ($In.PSObject.Properties['card'] -and $In.card) { [string]$In.card } else { '' })
                            Status = $(if ($In.PSObject.Properties['status'] -and $In.status) { [string]$In.status } else { '' })
                        }
                        if ($In.PSObject.Properties['at']) { $rgArgs['At'] = [int64]$In.at }
                        $rgFull = [bool]($In.PSObject.Properties['full'] -and $In.full)
                        $rgAns['link'] = Get-ChatqReplyLink $rgRc ([string]$In.aid) ([string]$In.event) $rgJob @rgArgs -Full:$rgFull
                    }
                    'window' {
                        # it throws where the state cannot be read or saved
                        try { Open-ChatqReplyWindow $rgRc; $rgAns['opened'] = $true } catch { $rgAns['opened'] = $false }
                    }
                    default { throw "no such op: $($In.op)" }
                }
            }
        }
    }
    if ([string]$In.op -ne 'link') {
        $rgFile = Get-NvRegisterFile $script:ChatqReplyPath $rgData
        # Open-ChatqReplyWindow starts a shut window from the real clock, which
        # no seam moves: a since a minute before it is the answer 'now-60'
        if ($null -ne $rgFile -and $rgFile.PSObject.Properties['since'] -and $rgFile.since -is [ValueType] -and [math]::Abs([int64]$rgFile.since - ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 60)) -lt 300) { $rgFile.since = 'now-60' }
        $rgAns['file'] = $rgFile
    }
    return $rgAns
}
