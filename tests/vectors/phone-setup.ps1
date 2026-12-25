# tests/vectors/phone-setup.ps1: native/vectors/phone-setup.json, the rules the
# native phone-setup window ports from the WPF dialog (docs/phone-setup-slint-spec.md
# 5.3). One file, a kind per rule, each answered by the pure PowerShell
# function the WPF one is a wrapper over (src/phone-setup.ps1):
#   joinPaste   ConvertFrom-ChatqJoinPaste: a pasted push URL or a bare key
#   deviceRow   Format-ChatqPhoneSetupDevice: a device as the list shows it
#   sameDevice  Test-ChatqPhoneSetupSameDevice: ticks against join.device
#   deviceList  Get-ChatqPhoneSetupDeviceList: the rows and the ticks
#   deviceTick  Get-ChatqPhoneSetupTicks: a click, held to what Join takes
#   replyDirty  Test-ChatqPhoneSetupReplyChanged: the replies box against the file
#   replyLine   Get-ChatqPhoneSetupReplyLine: the replies line and its tone
#   candidates  Get-ChatqPhoneSetupCandidates on a config.json and replies.json
# The change set (Get-ChatqPhoneSetupChangeSet) has no kind: no Rust answers
# it, the save op does (tests/sections/phone-setup-ops.ps1 pins it).
# The native side is native/overlay/src/phone/.

function New-NvPhoneSetupCase {
    param([string]$Name, [string]$Kind, [System.Collections.IDictionary]$With)
    $in = [ordered]@{ kind = $Kind }
    foreach ($k in @($With.Keys)) { $in[$k] = $With[$k] }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvPhoneSetupDevice {
    param([string]$Id, [string]$Name = '', [string]$Model = '', [string]$Type = '')
    return [ordered]@{ id = $Id; name = $Name; model = $Model; type = $Type }
}

function New-NvPhoneSetupCandidate {
    # one answer in replies.json, as Receive-ChatqPairing files it
    param([string]$Id, [string]$Label, [string]$Code, [string]$At, [string]$Of = 'pairidabcd')
    return [ordered]@{ pid = $Of; id = $Id; label = $Label; code = $Code; at = $At }
}

Register-NvVector -Name 'phone-setup' -About 'The rules of the phone-setup window the native one ports (docs/phone-setup-slint-spec.md 5.3), a kind per rule: joinPaste (ConvertFrom-ChatqJoinPaste: key, device, fromUrl), deviceRow (Format-ChatqPhoneSetupDevice: text), sameDevice (Test-ChatqPhoneSetupSameDevice: same), deviceList (Get-ChatqPhoneSetupDeviceList: rows of id, name, model, type, and the indexes ticked), deviceTick (Get-ChatqPhoneSetupTicks: the indexes ticked after a click and the note or null), replyDirty (Test-ChatqPhoneSetupReplyChanged: dirty), replyLine (Get-ChatqPhoneSetupReplyLine: text and tone) and candidates (Get-ChatqPhoneSetupCandidates on a config.json with a pairing and a replies.json, at the clock: id, label, code as 123 456, and at in UTC). Everything in src/phone-setup.ps1; the answers hold no secret.' -Cases {
    $d1 = New-NvPhoneSetupDevice 'aaaa1111' 'Pixel 8' 'Pixel 8 Pro' 'phone'
    $d2 = New-NvPhoneSetupDevice 'bbbb2222' 'Tablet' 'Tablet' 'tablet'
    $d3 = New-NvPhoneSetupDevice 'cccc3333' '' '' ''
    $d4 = New-NvPhoneSetupDevice 'dddd4444' 'Phone, old' 'x' 'phone'

    # --- joinPaste ------------------------------------------------------------
    New-NvPhoneSetupCase 'a bare key' 'joinPaste' ([ordered]@{ text = '0123456789abcdef0123456789abcdef' })
    New-NvPhoneSetupCase 'a bare key with spaces around it' 'joinPaste' ([ordered]@{ text = '  0123456789abcdef0123456789abcdef  ' })
    New-NvPhoneSetupCase 'nothing' 'joinPaste' ([ordered]@{ text = '' })
    New-NvPhoneSetupCase 'a push URL with a device id' 'joinPaste' ([ordered]@{ text = 'https://joinjoaomgcd.appspot.com/_ah/api/messaging/v1/sendPush?apikey=KEY123&deviceId=abc&title=x' })
    New-NvPhoneSetupCase 'a push URL with device ids' 'joinPaste' ([ordered]@{ text = 'https://joinjoaomgcd.appspot.com/_ah/api/messaging/v1/sendPush?deviceIds=a%2Cb&apikey=KEY123' })
    New-NvPhoneSetupCase 'a push URL with a device name' 'joinPaste' ([ordered]@{ text = 'https://x.example/sendPush?deviceNames=My%20Phone&apikey=KEY123' })
    New-NvPhoneSetupCase 'a push URL with no device' 'joinPaste' ([ordered]@{ text = 'https://x.example/sendPush?apikey=KEY123&text=hi' })

    # --- deviceRow ------------------------------------------------------------
    New-NvPhoneSetupCase 'a name and another model' 'deviceRow' ([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8'; model = 'Pixel 8 Pro' })
    New-NvPhoneSetupCase 'a name that is the model' 'deviceRow' ([ordered]@{ id = 'bbbb2222'; name = 'Tablet'; model = 'Tablet' })
    New-NvPhoneSetupCase 'no model' 'deviceRow' ([ordered]@{ id = 'bbbb2222'; name = 'Tablet'; model = '' })
    New-NvPhoneSetupCase 'no name' 'deviceRow' ([ordered]@{ id = 'cccc3333'; name = ''; model = 'Pixel' })
    New-NvPhoneSetupCase 'a group' 'deviceRow' ([ordered]@{ id = 'group.phone'; name = 'all phones'; model = '' })

    # --- sameDevice -----------------------------------------------------------
    New-NvPhoneSetupCase 'the saved id ticked' 'sameDevice' ([ordered]@{ device = 'aaaa1111'; picked = @([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8' }) })
    New-NvPhoneSetupCase 'the saved name, ticked by its id' 'sameDevice' ([ordered]@{ device = 'Pixel 8'; picked = @([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8' }) })
    New-NvPhoneSetupCase 'another device' 'sameDevice' ([ordered]@{ device = 'aaaa1111'; picked = @([ordered]@{ id = 'bbbb2222'; name = 'Tablet' }) })
    New-NvPhoneSetupCase 'one of two' 'sameDevice' ([ordered]@{ device = 'aaaa1111, bbbb2222'; picked = @([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8' }) })
    New-NvPhoneSetupCase 'two of two, in another order' 'sameDevice' ([ordered]@{ device = 'aaaa1111,bbbb2222'; picked = @([ordered]@{ id = 'bbbb2222'; name = 'Tablet' }, [ordered]@{ id = 'aaaa1111'; name = 'Pixel 8' }) })
    New-NvPhoneSetupCase 'none ticked, none saved' 'sameDevice' ([ordered]@{ device = ''; picked = @() })
    New-NvPhoneSetupCase 'one ticked, none saved' 'sameDevice' ([ordered]@{ device = ''; picked = @([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8' }) })

    # --- deviceList -----------------------------------------------------------
    New-NvPhoneSetupCase 'no lookup, nothing saved' 'deviceList' ([ordered]@{ found = @(); saved = @(); savedNames = @(); want = ''; ticked = @() })
    New-NvPhoneSetupCase 'no lookup, a saved device with its name' 'deviceList' ([ordered]@{ found = @(); saved = @('aaaa1111'); savedNames = @('Pixel 8'); want = 'aaaa1111'; ticked = @() })
    New-NvPhoneSetupCase 'no lookup, two saved with names' 'deviceList' ([ordered]@{ found = @(); saved = @('aaaa1111', 'bbbb2222'); savedNames = @('Pixel 8', 'Tablet'); want = 'aaaa1111,bbbb2222'; ticked = @() })
    New-NvPhoneSetupCase 'no lookup, two saved and one name' 'deviceList' ([ordered]@{ found = @(); saved = @('aaaa1111', 'bbbb2222'); savedNames = @('Pixel 8'); want = 'aaaa1111,bbbb2222'; ticked = @() })
    New-NvPhoneSetupCase 'no lookup, a saved group' 'deviceList' ([ordered]@{ found = @(); saved = @('group.android'); savedNames = @(); want = 'group.android'; ticked = @() })
    New-NvPhoneSetupCase 'a lookup of one device: it is ticked' 'deviceList' ([ordered]@{ found = @($d1); saved = @(); savedNames = @(); want = ''; ticked = @() })
    New-NvPhoneSetupCase 'a lookup of two devices: none ticked' 'deviceList' ([ordered]@{ found = @($d1, $d2); saved = @(); savedNames = @(); want = ''; ticked = @() })
    New-NvPhoneSetupCase 'a lookup of two, one wanted by id' 'deviceList' ([ordered]@{ found = @($d1, $d2); saved = @('bbbb2222'); savedNames = @('Tablet'); want = 'bbbb2222'; ticked = @() })
    New-NvPhoneSetupCase 'a lookup of two, one wanted by name' 'deviceList' ([ordered]@{ found = @($d1, $d2); saved = @('Tablet'); savedNames = @(); want = 'Tablet'; ticked = @() })
    New-NvPhoneSetupCase 'a lookup, what was ticked stays' 'deviceList' ([ordered]@{ found = @($d1, $d2); saved = @(); savedNames = @(); want = ''; ticked = @('aaaa1111', 'bbbb2222') })
    New-NvPhoneSetupCase 'a lookup, the saved one is not in it' 'deviceList' ([ordered]@{ found = @($d1, $d2); saved = @('zzzz9999'); savedNames = @('Gone'); want = 'zzzz9999'; ticked = @() })
    New-NvPhoneSetupCase 'a lookup of a nameless device and a named one' 'deviceList' ([ordered]@{ found = @($d3, $d1); saved = @(); savedNames = @(); want = ''; ticked = @() })
    New-NvPhoneSetupCase 'a lookup of one nameless device' 'deviceList' ([ordered]@{ found = @($d3); saved = @(); savedNames = @(); want = ''; ticked = @() })
    New-NvPhoneSetupCase 'a lookup with a name that has a comma' 'deviceList' ([ordered]@{ found = @($d4); saved = @(); savedNames = @(); want = ''; ticked = @() })
    New-NvPhoneSetupCase 'a want that matches nothing leaves no tick' 'deviceList' ([ordered]@{ found = @($d1); saved = @(); savedNames = @(); want = 'nope'; ticked = @() })

    # --- deviceTick -----------------------------------------------------------
    $rows = @('aaaa1111', 'bbbb2222', 'cccc3333', 'dddd4444', 'eeee5555', 'ffff6666', 'group.phone', 'group.android', 'group.all')
    New-NvPhoneSetupCase 'tick the first' 'deviceTick' ([ordered]@{ rows = $rows; ticked = @(); clicked = 0; on = $true })
    New-NvPhoneSetupCase 'tick a second' 'deviceTick' ([ordered]@{ rows = $rows; ticked = @(0); clicked = 1; on = $true })
    New-NvPhoneSetupCase 'untick one of two' 'deviceTick' ([ordered]@{ rows = $rows; ticked = @(0, 1); clicked = 1; on = $false })
    New-NvPhoneSetupCase 'a fifth is taken' 'deviceTick' ([ordered]@{ rows = $rows; ticked = @(0, 1, 2, 3); clicked = 4; on = $true })
    New-NvPhoneSetupCase 'a sixth is refused with a note' 'deviceTick' ([ordered]@{ rows = $rows; ticked = @(0, 1, 2, 3, 4); clicked = 5; on = $true })
    New-NvPhoneSetupCase 'a group clears the devices' 'deviceTick' ([ordered]@{ rows = $rows; ticked = @(0, 1); clicked = 6; on = $true })
    New-NvPhoneSetupCase 'a group clears another group' 'deviceTick' ([ordered]@{ rows = $rows; ticked = @(6); clicked = 7; on = $true })
    New-NvPhoneSetupCase 'a device clears the group' 'deviceTick' ([ordered]@{ rows = $rows; ticked = @(6); clicked = 0; on = $true })
    New-NvPhoneSetupCase 'a group with five devices ticked clears them, no note' 'deviceTick' ([ordered]@{ rows = $rows; ticked = @(0, 1, 2, 3, 4); clicked = 8; on = $true })
    New-NvPhoneSetupCase 'untick the group' 'deviceTick' ([ordered]@{ rows = $rows; ticked = @(6); clicked = 6; on = $false })

    # --- replyDirty -----------------------------------------------------------
    foreach ($fresh in $false, $true) {
        foreach ($on in $false, $true) {
            foreach ($ticked in $false, $true) {
                foreach ($link in $false, $true) {
                    New-NvPhoneSetupCase "ticked $ticked, on $on, fresh $fresh, link $link" 'replyDirty' ([ordered]@{ ticked = $ticked; on = $on; fresh = $fresh; link = $link })
                }
            }
        }
    }

    # --- replyLine ------------------------------------------------------------
    $statuses = '', 'not paired', 'paired - Pixel - listening until 02:10', 'waiting for the phone'
    foreach ($ticked in $false, $true) {
        foreach ($on in $false, $true) {
            foreach ($paired in $false, $true) {
                foreach ($waiting in $false, $true) {
                    foreach ($link in $false, $true) {
                        New-NvPhoneSetupCase "ticked $ticked, on $on, paired $paired, waiting $waiting, link $link" 'replyLine' ([ordered]@{ ticked = $ticked; on = $on; fresh = $false; paired = $paired; waiting = $waiting; link = $link; status = $(if ($paired) { $statuses[2] } else { $statuses[1] }) })
                    }
                }
            }
        }
    }
    New-NvPhoneSetupCase 'on and ticked, waiting for the phone' 'replyLine' ([ordered]@{ ticked = $true; on = $true; fresh = $false; paired = $false; waiting = $true; link = $true; status = $statuses[3] })
    New-NvPhoneSetupCase 'on and ticked, no status text' 'replyLine' ([ordered]@{ ticked = $true; on = $true; fresh = $false; paired = $false; waiting = $false; link = $false; status = $statuses[0] })
    New-NvPhoneSetupCase 'first setup, ticked, a way to the phone' 'replyLine' ([ordered]@{ ticked = $true; on = $false; fresh = $true; paired = $false; waiting = $false; link = $true; status = $statuses[0] })

    # --- candidates -----------------------------------------------------------
    $at1 = '2026-10-15T08:58:00.0000000Z'
    $at2 = '2026-10-15T08:59:30.0000000Z'
    $open = '2026-10-15T09:10:00.0000000Z'
    New-NvPhoneSetupCase 'no pairing' 'candidates' ([ordered]@{ pairing = $null; candidates = @() })
    New-NvPhoneSetupCase 'a pairing and no answer' 'candidates' ([ordered]@{ pairing = [ordered]@{ id = 'pairidabcd'; expires = $open }; candidates = @() })
    New-NvPhoneSetupCase 'one answer, the code as six digits' 'candidates' ([ordered]@{ pairing = [ordered]@{ id = 'pairidabcd'; expires = $open }; candidates = @((New-NvPhoneSetupCandidate 'one1' 'Pixel 8' '123456' $at1)) })
    New-NvPhoneSetupCase 'one answer, the code as shown' 'candidates' ([ordered]@{ pairing = [ordered]@{ id = 'pairidabcd'; expires = $open }; candidates = @((New-NvPhoneSetupCandidate 'one1' 'Pixel 8' '123 456' $at1)) })
    New-NvPhoneSetupCase 'two answers, oldest first' 'candidates' ([ordered]@{ pairing = [ordered]@{ id = 'pairidabcd'; expires = $open }; candidates = @((New-NvPhoneSetupCandidate 'one1' 'Pixel 8' '123456' $at1), (New-NvPhoneSetupCandidate 'two2' 'Tablet' '654321' $at2)) })
    New-NvPhoneSetupCase 'an answer with no label' 'candidates' ([ordered]@{ pairing = [ordered]@{ id = 'pairidabcd'; expires = $open }; candidates = @((New-NvPhoneSetupCandidate 'one1' '' '123456' $at1)) })
    New-NvPhoneSetupCase 'an answer to another pairing' 'candidates' ([ordered]@{ pairing = [ordered]@{ id = 'pairidabcd'; expires = $open }; candidates = @((New-NvPhoneSetupCandidate 'one1' 'Pixel 8' '123456' $at1 'otherpairid')) })
    New-NvPhoneSetupCase 'a pairing that ran out' 'candidates' ([ordered]@{ pairing = [ordered]@{ id = 'pairidabcd'; expires = '2026-10-15T08:55:00.0000000Z' }; candidates = @((New-NvPhoneSetupCandidate 'one1' 'Pixel 8' '123456' $at1)) })
    New-NvPhoneSetupCase 'a code that is not six digits' 'candidates' ([ordered]@{ pairing = [ordered]@{ id = 'pairidabcd'; expires = $open }; candidates = @((New-NvPhoneSetupCandidate 'one1' 'Pixel 8' '12345' $at1)) })
} -Expect {
    param($In, $Name)
    $kind = [string]$In.kind
    switch ($kind) {
        'joinPaste' {
            $p = ConvertFrom-ChatqJoinPaste ([string]$In.text)
            return [ordered]@{ key = [string]$p.Key; device = $(if ($null -eq $p.Device) { $null } else { [string]$p.Device }); fromUrl = [bool]$p.FromUrl }
        }
        'deviceRow' {
            return [ordered]@{ text = [string](Format-ChatqPhoneSetupDevice ([pscustomobject]@{ Id = [string]$In.id; Name = [string]$In.name; Model = [string]$In.model })) }
        }
        'sameDevice' {
            $picked = @(@($In.picked) | ForEach-Object { [pscustomobject]@{ Id = [string]$_.id; Name = [string]$_.name } })
            return [ordered]@{ same = [bool](Test-ChatqPhoneSetupSameDevice ([pscustomobject]@{ Device = [string]$In.device }) $picked) }
        }
        'deviceList' {
            $found = @(@($In.found) | ForEach-Object { [pscustomobject]@{ Id = [string]$_.id; Name = [string]$_.name; Model = [string]$_.model; Type = [string]$_.type } })
            $r = Get-ChatqPhoneSetupDeviceList -Found $found -Saved @(@($In.saved) | ForEach-Object { [string]$_ }) -SavedNames @(@($In.savedNames) | ForEach-Object { [string]$_ }) -Want ([string]$In.want) -Ticked @(@($In.ticked) | ForEach-Object { [string]$_ }) -Groups @(Get-ChatqPhoneSetupGroups)
            return [ordered]@{
                rows = @($r.Rows | ForEach-Object { [ordered]@{ id = [string]$_.Id; name = [string]$_.Name; model = [string]$_.Model; type = [string]$_.Type } })
                ticks = @($r.Ticks | ForEach-Object { [int]$_ })
            }
        }
        'deviceTick' {
            $rows = @(@($In.rows) | ForEach-Object { [pscustomobject]@{ Id = [string]$_ } })
            $r = Get-ChatqPhoneSetupTicks -Rows $rows -Ticked @(@($In.ticked) | ForEach-Object { [int]$_ }) -Clicked ([int]$In.clicked) -On ([bool]$In.on)
            return [ordered]@{ ticks = @($r.Ticks | ForEach-Object { [int]$_ }); note = $(if ($r.Note) { [string]$r.Note } else { $null }) }
        }
        'replyDirty' {
            return [ordered]@{ dirty = [bool](Test-ChatqPhoneSetupReplyChanged -Ticked ([bool]$In.ticked) -On ([bool]$In.on) -Fresh ([bool]$In.fresh) -Link ([bool]$In.link)) }
        }
        'replyLine' {
            $r = Get-ChatqPhoneSetupReplyLine -Ticked ([bool]$In.ticked) -On ([bool]$In.on) -Fresh ([bool]$In.fresh) -Paired ([bool]$In.paired) -Waiting ([bool]$In.waiting) -Link ([bool]$In.link) -Status ([string]$In.status)
            return [ordered]@{ text = [string]$r.Text; tone = [string]$r.Tone }
        }
        'candidates' {
            $null = Enter-NvData $Name
            Use-NvTimeZone 'UTC' {
                Use-NvClock '2026-10-15T09:00:00.0000000Z' {
                    $cfg = [ordered]@{ reply = [ordered]@{ on = $true } }
                    if ($In.pairing) { $cfg.reply.pairing = [ordered]@{ id = [string]$In.pairing.id; expires = [string]$In.pairing.expires; key = [ordered]@{ value = 'pair-key-json'; protected = $false } } }
                    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $script:ChatqConfigPath) -Force
                    [System.IO.File]::WriteAllText($script:ChatqConfigPath, (ConvertTo-NvJson $cfg), (New-Object System.Text.UTF8Encoding $false))
                    $st = [ordered]@{ pairCandidates = @(@($In.candidates) | ForEach-Object { [ordered]@{ pid = [string]$_.pid; id = [string]$_.id; label = [string]$_.label; code = [string]$_.code; at = [string]$_.at; d = 'ZGF0YQ'; expires = '2026-10-15T09:20:00.0000000Z' } }) }
                    [System.IO.File]::WriteAllText($script:ChatqReplyPath, (ConvertTo-NvJson $st), (New-Object System.Text.UTF8Encoding $false))
                    $rows = @(Get-ChatqPhoneSetupCandidates ([pscustomobject]@{ Cfg = (Get-ChatqConfig) }))
                    return [ordered]@{ candidates = @($rows | ForEach-Object { [ordered]@{ id = [string]$_.Id; label = [string]$_.Label; code = [string]$_.Code; at = $(if ($_.At) { ([datetime]$_.At).ToUniversalTime().ToString('o') } else { $null }) } }) }
                }
            }
        }
        default { throw "no such kind: $kind" }
    }
}
