# tests/vectors/phone-read.ps1: native/vectors/phone-read.json, the phone
# setup window's read op: Get-ChatqPhoneSetupRead (src/phone-setup.ps1) of
# data/config.json and data/replies.json at a fixed clock, zone and culture,
# the whole { form, reply }, with Get-ChatqPhoneStatusText's line as
# reply.status. chatq_core::phonesetup is the native side, run by
# native/crates/chatq-core/tests/phone_read_vectors.rs. Every secret in an
# input is made up and written unprotected, as Protect-ChatqSecret writes one
# where DPAPI is not used; none comes out in an answer.

function New-NvPhoneReadSecret {
    param([string]$Value)
    return [ordered]@{ value = $Value; protected = $false }
}

function New-NvPhoneReadCase {
    # one case: config.json from $Config (no file for $null), replies.json
    # from $Replies (an object, or a text as it is; no file for $null), the
    # clock at 09:00 UTC on a Thursday
    param([string]$Name, $Config, $Replies, [string]$Zone = 'UTC', [int]$Off = 0, [string]$Culture = 'en-US', [string]$TimeSep = ':')
    $in = [ordered]@{ zone = $Zone; utcOffsetMinutes = $Off; now = '2026-10-15T09:00:00.0000000Z'; culture = $Culture; timeSep = $TimeSep }
    if ($null -ne $Config) { $in['config'] = $Config }
    if ($Replies -is [string]) { $in['repliesText'] = $Replies }
    elseif ($null -ne $Replies) { $in['replies'] = $Replies }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvPhoneReadReply {
    # a reply block switched on with a paired phone, $Set's fields over it
    param([System.Collections.IDictionary]$Set)
    $rp = [ordered]@{ on = $true; topic = (New-NvPhoneReadSecret 'topic-invented'); key = (New-NvPhoneReadSecret 'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8') }
    if ($Set) { foreach ($k in @($Set.Keys)) { $rp[$k] = $Set[$k] } }
    return $rp
}

function New-NvPhoneReadPairing {
    param([System.Collections.IDictionary]$Set)
    $p = [ordered]@{ id = 'pairidabcd'; expires = '2026-10-15T09:05:00.0000000Z'; key = (New-NvPhoneReadSecret 'pair-key-invented') }
    if ($Set) { foreach ($k in @($Set.Keys)) { $p[$k] = $Set[$k] } }
    return $p
}

function New-NvPhoneReadAnswer {
    param([int]$N, [string]$Pid_ = 'pairidabcd', [string]$Label = 'Pixel', [string]$Code = '123456', [string]$Expires = '2026-10-15T09:05:00.0000000Z')
    return [ordered]@{ pid = $Pid_; id = "answer$N"; label = $Label; code = $Code; at = "2026-10-15T08:5$($N):00.0000000Z"; d = (New-NvPhoneReadSecret 'device-key-invented'); expires = $Expires }
}

Register-NvVector -Name 'phone-read' -About 'The phone setup window''s read op: Get-ChatqPhoneSetupRead (src/phone-setup.ps1) of data/config.json and data/replies.json at the clock, in the zone and the culture - the whole { form, reply } (docs/phone-setup-slint-spec.md 4.4), reply.status being Get-ChatqPhoneStatusText (src/phone.ps1) with Get-ChatqBoardStatusParts (src/phone-board.ps1). Secrets are made up, {value, protected: false}; no key, token or topic is in an answer.' -Cases {
    $join = [ordered]@{ apiKey = (New-NvPhoneReadSecret 'apikey-invented'); device = 'dev1,dev2'; deviceName = 'Pixel,Tab'; say = @('done', 'test', 'nothing') }
    $ntfy = [ordered]@{ topic = (New-NvPhoneReadSecret 'ntfy-topic-invented'); token = (New-NvPhoneReadSecret 'ntfy-token-invented'); server = 'https://ntfy.example/' }
    $full = [ordered]@{
        join = $join; ntfy = $ntfy; command = 'notify.cmd'; commandLinks = $true
        phoneEvents = @('failed', 'DONE', 'usage'); quietMinutes = 10; phoneWhilePresent = $true; liveAlerts = $false; toast = $false
        reply = (New-NvPhoneReadReply ([ordered]@{ full = $false; compose = $false; listen = 'Always'; tunnel = 'my-tunnel'; relay = 'https://relay.example/'; trustJoin = $true; phone = 'Pixel 9'; pairedAt = '2026-10-14T07:30:00.0000000Z' }))
        permit = [ordered]@{ on = $true; waitMinutes = 40; chats = $false }; ask = [ordered]@{ on = $true }
        usage = [ordered]@{ alerts = $false; reset = $false; at = '90, 75' }; tasks = [ordered]@{ alerts = $false; minSeconds = '60' }
        quietHours = [ordered]@{ from = '22:00'; to = '06:30'; urgent = @('done', 'failed') }
    }

    New-NvPhoneReadCase 'no config.json' $null
    New-NvPhoneReadCase 'an empty config' ([ordered]@{})
    New-NvPhoneReadCase 'every setting' $full
    New-NvPhoneReadCase 'every setting, a zone east of UTC' $full -Zone 'India Standard Time' -Off 330

    # --- the devices ------------------------------------------------------
    New-NvPhoneReadCase 'devices, one name for two ids' ([ordered]@{ join = [ordered]@{ device = 'dev1,dev2'; deviceName = 'Pixel' } })
    New-NvPhoneReadCase 'devices, a group and an id' ([ordered]@{ join = [ordered]@{ apiKey = (New-NvPhoneReadSecret 'apikey-invented'); device = 'group.android' } })
    New-NvPhoneReadCase 'join with say as one word' ([ordered]@{ join = [ordered]@{ device = 'dev1'; say = 'done' } })
    New-NvPhoneReadCase 'join with an empty key and device' ([ordered]@{ join = [ordered]@{ apiKey = (New-NvPhoneReadSecret ''); device = '' } })

    # --- approvals in your own chats --------------------------------------
    New-NvPhoneReadCase 'permit, no chats' ([ordered]@{ permit = [ordered]@{ on = $true } })
    $nullChats = [ordered]@{ on = $true }
    $nullChats['chats'] = $null
    New-NvPhoneReadCase 'permit, chats null' ([ordered]@{ permit = $nullChats })
    foreach ($v in $true, $false, 'true', 1) {
        New-NvPhoneReadCase "permit, chats $($v.GetType().Name) $v" ([ordered]@{ permit = [ordered]@{ on = $true; chats = $v } })
    }

    # --- the events -------------------------------------------------------
    New-NvPhoneReadCase 'phone events, an empty list' ([ordered]@{ phoneEvents = @() })
    New-NvPhoneReadCase 'phone events, one' ([ordered]@{ phoneEvents = @('done') })
    New-NvPhoneReadCase 'phone events, a lone word' ([ordered]@{ phoneEvents = 'needs input' })
    New-NvPhoneReadCase 'quiet hours, no urgent' ([ordered]@{ quietHours = [ordered]@{ from = '23:00'; to = '07:00' } })
    New-NvPhoneReadCase 'quiet hours, an empty urgent' ([ordered]@{ quietHours = [ordered]@{ from = '23:00'; to = '07:00'; urgent = @() } })
    New-NvPhoneReadCase 'quiet hours, one urgent' ([ordered]@{ quietHours = [ordered]@{ from = '23:00'; to = '07:00'; urgent = 'needs input' } })
    New-NvPhoneReadCase 'quiet hours of no length' ([ordered]@{ quietHours = [ordered]@{ from = '07:00'; to = '07:00'; urgent = @('done') } })

    # --- the casts --------------------------------------------------------
    $nullQuiet = [ordered]@{}
    $nullQuiet['quietMinutes'] = $null
    New-NvPhoneReadCase 'quietMinutes null' $nullQuiet
    foreach ($v in '', ' 3.5 ', 2.5, $true, 0) {
        New-NvPhoneReadCase "quietMinutes $($v.GetType().Name) '$v'" ([ordered]@{ quietMinutes = $v })
    }
    foreach ($v in 'False', 0, 'no') {
        New-NvPhoneReadCase "liveAlerts and toast $($v.GetType().Name) '$v'" ([ordered]@{ liveAlerts = $v; toast = $v; phoneWhilePresent = $v })
    }
    foreach ($v in 'true', 1, 'yes') {
        New-NvPhoneReadCase "commandLinks $($v.GetType().Name) '$v'" ([ordered]@{ command = 'x'; commandLinks = $v })
    }
    New-NvPhoneReadCase 'usage and tasks that are not booleans' ([ordered]@{ usage = [ordered]@{ alerts = 'false'; reset = 0; at = @(50, 80, 95) }; tasks = [ordered]@{ alerts = 'false'; minSeconds = 0 } })
    New-NvPhoneReadCase 'usage and tasks out of range' ([ordered]@{ usage = [ordered]@{ at = @(1, 2, 3, 4) }; tasks = [ordered]@{ minSeconds = 100000 } })
    New-NvPhoneReadCase 'a tunnel and a relay that are none' ([ordered]@{ reply = (New-NvPhoneReadReply ([ordered]@{ tunnel = '-x'; relay = 'http://relay.example'; listen = 'sometimes' })) })

    # --- the status line --------------------------------------------------
    $on = [ordered]@{ reply = (New-NvPhoneReadReply ([ordered]@{ phone = 'Pixel'; pairedAt = '2026-10-15T08:00:00.0000000Z' })) }
    $listen = [ordered]@{ reply = (New-NvPhoneReadReply ([ordered]@{ listen = 'always' })) }
    $times = [ordered]@{ openUntil = '2026-10-15T11:00:00.0000000Z'; lastReplyAt = '2026-10-14T23:15:00.0000000Z' }
    New-NvPhoneReadCase 'replies switched off' ([ordered]@{ reply = [ordered]@{ on = $false } })
    New-NvPhoneReadCase 'on, not paired' ([ordered]@{ reply = [ordered]@{ on = $true } })
    New-NvPhoneReadCase 'paired, no replies.json' $on
    New-NvPhoneReadCase 'paired, listening and a reply yesterday' $on $times
    New-NvPhoneReadCase 'paired, another time separator' $on $times -Culture 'fi-FI' -TimeSep '.'
    New-NvPhoneReadCase 'paired, the listening over' $on ([ordered]@{ openUntil = '2026-10-15T08:00:00.0000000Z' })
    New-NvPhoneReadCase 'paired yesterday' ([ordered]@{ reply = (New-NvPhoneReadReply ([ordered]@{ pairedAt = '2026-10-12T08:00:00.0000000Z' })) })
    New-NvPhoneReadCase 'listening always, standing' $listen ([ordered]@{ standing = $true })
    New-NvPhoneReadCase 'listening always, stopped' $listen ([ordered]@{ standing = $false })
    New-NvPhoneReadCase 'listening always, replies.json unreadable' $listen '{'
    New-NvPhoneReadCase 'paired, replies.json unreadable' $on 'not json'

    # --- a pairing waiting ------------------------------------------------
    $waiting = [ordered]@{ reply = (New-NvPhoneReadReply ([ordered]@{ pairing = (New-NvPhoneReadPairing) })) }
    New-NvPhoneReadCase 'a pairing waiting, no answer' $waiting
    New-NvPhoneReadCase 'a pairing waiting, one answer' $waiting ([ordered]@{ pairCandidates = @((New-NvPhoneReadAnswer 1)) })
    New-NvPhoneReadCase 'a pairing waiting, answers of all kinds' $waiting ([ordered]@{ pairCandidates = @(
                (New-NvPhoneReadAnswer 1 -Label '' -Code '654 321')
                (New-NvPhoneReadAnswer 2 -Pid_ 'otherpairi')
                (New-NvPhoneReadAnswer 3 -Expires '2026-10-15T08:59:00.0000000Z')
                (New-NvPhoneReadAnswer 4 -Code 'abc')
                (New-NvPhoneReadAnswer 5)
                (New-NvPhoneReadAnswer 6)
                (New-NvPhoneReadAnswer 7)
                (New-NvPhoneReadAnswer 8)) })
    New-NvPhoneReadCase 'a pairing waiting, replies.json unreadable' $waiting '{'
    New-NvPhoneReadCase 'a pairing waiting, east of UTC' $waiting ([ordered]@{ pairCandidates = @((New-NvPhoneReadAnswer 1)) }) -Zone 'India Standard Time' -Off 330
    New-NvPhoneReadCase 'a pairing by Join alone, trusted' ([ordered]@{ reply = (New-NvPhoneReadReply ([ordered]@{ trustJoin = $true; pairing = (New-NvPhoneReadPairing ([ordered]@{ joinOnly = $true })) })) })
    New-NvPhoneReadCase 'a pairing shown as a QR code' ([ordered]@{ reply = (New-NvPhoneReadReply ([ordered]@{ pairing = (New-NvPhoneReadPairing ([ordered]@{ qr = $true })) })) })
    New-NvPhoneReadCase 'a pairing run out' ([ordered]@{ reply = (New-NvPhoneReadReply ([ordered]@{ pairing = (New-NvPhoneReadPairing ([ordered]@{ expires = '2026-10-15T08:00:00.0000000Z' })) })) }) ([ordered]@{ pairCandidates = @((New-NvPhoneReadAnswer 1)) })
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    Use-NvTimeZone ([string]$In.zone) {
        Use-NvClock ([string]$In.now) {
            Use-NvCulture ([string]$In.culture) {
                $off = [System.TimeZoneInfo]::Local.GetUtcOffset((Get-Date)).TotalMinutes
                if ($off -ne [int]$In.utcOffsetMinutes) { throw "$($In.zone) is $off minutes from UTC, not $($In.utcOffsetMinutes)" }
                $sep = [System.Threading.Thread]::CurrentThread.CurrentCulture.DateTimeFormat.TimeSeparator
                if ($sep -cne [string]$In.timeSep) { throw "$($In.culture) separates time with '$sep'" }
                $utf8 = New-Object System.Text.UTF8Encoding $false
                $null = New-Item -ItemType Directory -Path (Split-Path -Parent $script:ChatqConfigPath) -Force
                if ($In.PSObject.Properties['config']) { [System.IO.File]::WriteAllText($script:ChatqConfigPath, (ConvertTo-NvJson $In.config), $utf8) }
                if ($In.PSObject.Properties['repliesText']) { [System.IO.File]::WriteAllText($script:ChatqReplyPath, [string]$In.repliesText, $utf8) }
                elseif ($In.PSObject.Properties['replies']) { [System.IO.File]::WriteAllText($script:ChatqReplyPath, (ConvertTo-NvJson $In.replies), $utf8) }
                $x = Get-ChatqPhoneSetupRead
                return [ordered]@{ form = $x.form; reply = $x.reply }
            }
        }
    }
}
