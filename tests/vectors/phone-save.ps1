# tests/vectors/phone-save.ps1: native/vectors/phone-save.json, what the setup
# window's Save does to config.json: Invoke-ChatqPhoneSetupOp's save branch
# (src/phone-setup.ps1) over Set-ChatqNotifyConfig (src/phone.ps1), run over
# an Enter-NvData data/. chatq_core::phonechange and chatq_core::phonesave
# are the native side, run by
# native/crates/chatq-core/tests/phone_save_vectors.rs.
#
# A secret is {seal: <text>} both ways. What would start a watcher, move the
# reply cursor, send or install is a stand-in that notes it was asked for.
# Every key, topic and address here is made up. An input marked `declines`
# ('both', or 'core') is one the Rust side hands back to PowerShell.

function Get-NvPhoneSaveKey {
    # a phone's key, as a paired config holds it: 32 bytes in base64url
    return ConvertTo-ChatqB64Url ([byte[]](, [byte]7 * 32))
}

function Expand-NvPhoneSaveSecret {
    # {seal} sealed as config.json keeps a secret
    param($V)
    if ($null -eq $V -or $V -is [string] -or $V -is [ValueType]) { return $V }
    if ($V.GetType().FullName -eq 'System.Management.Automation.PSCustomObject') {
        $names = @($V.PSObject.Properties | ForEach-Object { $_.Name })
        if ($names.Count -eq 1 -and $names[0] -ceq 'seal') { return [pscustomobject](Protect-ChatqSecret ([string]$V.seal)) }
        $o = [ordered]@{}
        foreach ($p in $V.PSObject.Properties) { $o[$p.Name] = Expand-NvPhoneSaveSecret $p.Value }
        return [pscustomobject]$o
    }
    return , @(foreach ($x in $V) { Expand-NvPhoneSaveSecret $x })
}

function Hide-NvPhoneSaveSecret {
    # {value, protected} as {seal: <what it opens to>}
    param($V)
    if ($null -eq $V -or $V -is [string] -or $V -is [ValueType]) { return $V }
    if ($V.GetType().FullName -eq 'System.Management.Automation.PSCustomObject') {
        $names = @($V.PSObject.Properties | ForEach-Object { $_.Name })
        if ($names.Count -eq 2 -and $names -ccontains 'value' -and $names -ccontains 'protected') {
            return [ordered]@{ seal = [string](Unprotect-ChatqSecret $V) }
        }
        $o = [ordered]@{}
        foreach ($p in $V.PSObject.Properties) { $o[$p.Name] = Hide-NvPhoneSaveSecret $p.Value }
        return $o
    }
    return , @(foreach ($x in $V) { Hide-NvPhoneSaveSecret $x })
}

function New-NvPhoneSaveConfig {
    # join alone and replies on, no phone paired; -Reply's fields over the
    # reply block and -More's over the file, a $null value dropping one
    param([System.Collections.IDictionary]$Reply, [System.Collections.IDictionary]$More, [switch]$Paired)
    $rp = [ordered]@{ on = $true }
    if ($Paired) { $rp['topic'] = [ordered]@{ seal = 'topic-old' }; $rp['key'] = [ordered]@{ seal = (Get-NvPhoneSaveKey) } }
    if ($Reply) { foreach ($k in @($Reply.Keys | Sort-Object)) { if ($null -eq $Reply[$k]) { $rp.Remove($k) } else { $rp[$k] = $Reply[$k] } } }
    $c = [ordered]@{ join = [ordered]@{ apiKey = [ordered]@{ seal = 'key-old' }; device = 'aaaa1111' }; reply = $rp }
    if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { if ($null -eq $More[$k]) { $c.Remove($k) } else { $c[$k] = $More[$k] } } }
    return $c
}

function New-NvPhoneSaveCase {
    # -Was over what a window filled from New-NvPhoneSaveConfig holds, the
    # form as it would send it unchanged, -Form over that
    param([string]$Name, $Config, [System.Collections.IDictionary]$Was, [System.Collections.IDictionary]$Form, [switch]$Pair, [string]$Declines)
    $w = [ordered]@{
        hasKey = $true; device = 'aaaa1111'; deviceName = ''; events = @('started', 'needs input', 'done', 'failed', 'limited', 'overloaded', 'waiting', 'usage')
        quiet = '5'; present = $false; live = $true; toast = $true; replyOn = $true; replyFresh = $false; trustJoin = $false
        permit = $false; permitChats = $true; ask = $true; full = $true; compose = $true; listen = $false; tunnel = ''; relay = ''
        hasTopic = $false; hasToken = $false; server = ''; command = ''; commandLinks = $false
        usage = $true; usageAt = '90'; reset = $true; tasks = $true; taskMin = '30'
        quietHours = $false; from = '00:00'; to = '07:00'; urgent = @('failed'); say = @()
    }
    if ($Was) { foreach ($k in @($Was.Keys | Sort-Object)) { $w[$k] = $Was[$k] } }
    $f = [ordered]@{ key = ''; topic = ''; token = ''; devices = @() }
    foreach ($k in @($w.Keys)) { if ($k -notin 'device', 'deviceName', 'replyFresh', 'hasToken') { $f[$k] = $w[$k] } }
    if ($w.device) { $f.devices = @(@($w.device -split ',') | ForEach-Object { [ordered]@{ id = $_; name = ''; ticked = $true } }) }
    if ($Form) { foreach ($k in @($Form.Keys | Sort-Object)) { $f[$k] = $Form[$k] } }
    $in = [ordered]@{ config = $Config; form = $f; was = $w; pair = [bool]$Pair }
    if ($Declines) { $in['declines'] = $Declines }
    return [ordered]@{ name = $Name; input = $in }
}

Register-NvVector -Name 'phone-save' -About 'What Save of the phone-setup window does: Invoke-ChatqPhoneSetupOp save (src/phone-setup.ps1) over Set-ChatqNotifyConfig (src/phone.ps1) - ok, code, error, nothing, warn, next, the refusal''s warn lines, config.json afterwards (secrets as {seal}), and what would have been started, reset or sent (calls). Every secret and address is invented.' -Cases {
    $plain = New-NvPhoneSaveConfig
    $paired = New-NvPhoneSaveConfig -Paired
    $none = New-NvPhoneSaveConfig -More @{ join = $null; reply = $null }
    $first = @{ hasKey = $false; device = ''; replyOn = $false; replyFresh = $true }
    $firstForm = @{ replyOn = $true }
    $pix = [ordered]@{ id = 'bbbb2222'; name = 'Pixel 8'; ticked = $true }

    New-NvPhoneSaveCase 'nothing changed' $plain
    New-NvPhoneSaveCase 'Pair on a clean form' $plain -Pair
    New-NvPhoneSaveCase 'Pair with replies off turns them on over an unticked box' (New-NvPhoneSaveConfig -Reply @{ on = $false }) -Was @{ replyOn = $false } -Pair
    New-NvPhoneSaveCase 'Pair pressed with the box unticked' $plain -Form @{ replyOn = $false } -Pair
    New-NvPhoneSaveCase 'only the questions box changed' $plain -Form @{ ask = $false }
    New-NvPhoneSaveCase 'no way to the phone, nothing else' $none -Was @{ hasKey = $false; device = ''; replyOn = $false } -Form @{ replyOn = $true } -Pair
    New-NvPhoneSaveCase 'no way, the rest saves' $none -Was @{ hasKey = $false; device = ''; replyOn = $false } -Form @{ replyOn = $true; quiet = '9' }
    New-NvPhoneSaveCase 'questions with a pairing' $plain -Was @{ replyOn = $false } -Form @{ replyOn = $true; ask = $false }
    New-NvPhoneSaveCase 'questions with no way' $none -Was @{ hasKey = $false; device = ''; replyOn = $false } -Form @{ replyOn = $true; ask = $false }
    New-NvPhoneSaveCase 'questions with the first setup default' $none -Was $first -Form @{ replyOn = $true; ask = $false }
    New-NvPhoneSaveCase 'the first setup default with no way saves the rest' $none -Was $first -Form @{ replyOn = $true; quiet = '9' }
    New-NvPhoneSaveCase 'the first setup default with a key pairs' $none -Was $first -Form @{ replyOn = $true; key = 'KEY123' }
    New-NvPhoneSaveCase 'a command given the link is a way' $none -Was @{ hasKey = $false; device = ''; replyOn = $false } -Form @{ replyOn = $true; command = 'Write-Output 1'; commandLinks = $true }
    New-NvPhoneSaveCase 'the unticked first setup box resets replies' $none -Was $first
    New-NvPhoneSaveCase 'replies off' $paired -Form @{ replyOn = $false }
    New-NvPhoneSaveCase 'replies on again for a paired phone' (New-NvPhoneSaveConfig -Paired -Reply @{ on = $false }) -Was @{ replyOn = $false } -Form @{ replyOn = $true }
    New-NvPhoneSaveCase 'replies on with no channel' (New-NvPhoneSaveConfig -Paired -Reply @{ on = $false } -More @{ join = $null }) -Was @{ hasKey = $false; device = ''; replyOn = $false } -Form @{ replyOn = $true }

    New-NvPhoneSaveCase 'a key typed, no join yet' $none -Was $first -Form @{ key = ' KEY123 ' }
    New-NvPhoneSaveCase 'a pasted push URL' $plain -Form @{ key = 'https://x.example/sendPush?apikey=KEY456&deviceId=cccc3333' }
    New-NvPhoneSaveCase 'two devices pasted' $plain -Form @{ key = 'https://x.example/sendPush?apikey=KEY456&deviceIds=cccc3333%2Cdddd4444%2CCCCC3333' }
    New-NvPhoneSaveCase 'another device with its name' $plain -Form @{ devices = @($pix) }
    New-NvPhoneSaveCase 'the device name dropped' (New-NvPhoneSaveConfig -More @{ join = [ordered]@{ apiKey = [ordered]@{ seal = 'key-old' }; device = 'aaaa1111'; deviceName = 'Old' } }) -Form @{ devices = @([ordered]@{ id = 'cccc3333'; name = ''; ticked = $true }) } -Was @{ deviceName = 'Old' }
    New-NvPhoneSaveCase 'a device name only, with no join: nothing written' (New-NvPhoneSaveConfig -More @{ join = $null }) -Form @{ devices = @([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8'; ticked = $true }) }
    New-NvPhoneSaveCase 'too many devices' $plain -Form @{ devices = @(1..6 | ForEach-Object { [ordered]@{ id = "d$_"; name = ''; ticked = $true } }) }
    New-NvPhoneSaveCase 'a group in a device list' $plain -Form @{ devices = @([ordered]@{ id = 'group.phone'; name = ''; ticked = $true }, $pix) }
    New-NvPhoneSaveCase 'say with no Join' (New-NvPhoneSaveConfig -More @{ join = $null }) -Was @{ hasKey = $false; device = '' } -Form @{ say = @('done'); sayEnabled = $true }
    New-NvPhoneSaveCase 'say with a key typed now' (New-NvPhoneSaveConfig -More @{ join = $null }) -Was @{ hasKey = $false; device = '' } -Form @{ key = 'KEY123'; say = @('done', 'test'); sayEnabled = $true }
    New-NvPhoneSaveCase 'say, one not among the events' $plain -Form @{ events = @('done'); say = @('done', 'failed'); sayEnabled = $true; sayUsable = @('done', 'failed') }
    New-NvPhoneSaveCase 'say none' (New-NvPhoneSaveConfig -More @{ join = [ordered]@{ apiKey = [ordered]@{ seal = 'key-old' }; device = 'aaaa1111'; say = @('done') } }) -Was @{ say = @('done') } -Form @{ say = @(); sayEnabled = $true }
    New-NvPhoneSaveCase 'a bad tunnel name' $plain -Form @{ tunnel = 'bad name!' }
    New-NvPhoneSaveCase 'a bad relay' $plain -Form @{ relay = 'http://relay.example' }
    New-NvPhoneSaveCase 'the devices are checked before the tunnel' $plain -Form @{ tunnel = 'bad name!'; devices = @([ordered]@{ id = 'group.all'; name = ''; ticked = $true }, $pix) }
    New-NvPhoneSaveCase 'the tunnel is checked before the relay' $plain -Form @{ tunnel = 'bad name!'; relay = 'http://relay.example' }

    New-NvPhoneSaveCase 'ntfy with its server and token' $plain -Form @{ topic = ' topic-new '; server = 'https://ntfy.example/'; token = ' tok ' }
    New-NvPhoneSaveCase 'a token for a server over http' (New-NvPhoneSaveConfig -More @{ ntfy = [ordered]@{ topic = [ordered]@{ seal = 'topic-n' }; server = 'http://ntfy.example' } }) -Was @{ hasTopic = $true; server = 'http://ntfy.example' } -Form @{ token = 'tok' }
    New-NvPhoneSaveCase 'the server back to ntfy.sh' (New-NvPhoneSaveConfig -More @{ ntfy = [ordered]@{ topic = [ordered]@{ seal = 'topic-n' }; server = 'https://ntfy.example' } }) -Was @{ hasTopic = $true; server = 'https://ntfy.example' } -Form @{ server = '' }
    New-NvPhoneSaveCase 'a command set' $plain -Form @{ command = 'Write-Output 1' }
    New-NvPhoneSaveCase 'a command removed' (New-NvPhoneSaveConfig -More @{ command = 'Write-Output 1' }) -Was @{ command = 'Write-Output 1' } -Form @{ command = '' }
    New-NvPhoneSaveCase 'command links with no command' $plain -Form @{ commandLinks = $true }
    New-NvPhoneSaveCase 'toast, quiet, present, live' $plain -Form @{ toast = $false; quiet = '0'; present = $true; live = $false }
    New-NvPhoneSaveCase 'the keys that go when off' (New-NvPhoneSaveConfig -Reply @{ trustJoin = $true; tunnel = 'pc'; relay = 'https://relay.example' } -More @{ phoneWhilePresent = $true; phoneEvents = @('done'); quietHours = [ordered]@{ from = '00:00'; to = '07:00' } }) -Was @{ present = $true; trustJoin = $true; events = @('done'); tunnel = 'pc'; relay = 'https://relay.example'; quietHours = $true } -Form @{ present = $false; trustJoin = $false; events = @('started', 'needs input', 'done', 'failed', 'limited', 'overloaded', 'waiting', 'usage'); tunnel = ''; relay = ''; quietHours = $false }
    New-NvPhoneSaveCase 'unknown keys stay' (New-NvPhoneSaveConfig -Reply @{ extra = 'r' } -More @{ extra = [ordered]@{ a = 1 }; Toast = $true }) -Form @{ toast = $false }
    New-NvPhoneSaveCase 'trust Join, Join alone' $plain -Form @{ trustJoin = $true }
    New-NvPhoneSaveCase 'trust Join beside ntfy' (New-NvPhoneSaveConfig -More @{ ntfy = [ordered]@{ topic = [ordered]@{ seal = 'topic-n' } } }) -Was @{ hasTopic = $true } -Form @{ trustJoin = $true }
    New-NvPhoneSaveCase 'trust Join off with no reply block' (New-NvPhoneSaveConfig -More @{ reply = $null }) -Was @{ trustJoin = $true; replyOn = $false } -Form @{ trustJoin = $false }
    New-NvPhoneSaveCase 'one event' $plain -Form @{ events = @('done') }
    New-NvPhoneSaveCase 'whole answers, board, listen always' $paired -Form @{ full = $false; compose = $false; listen = $true }
    New-NvPhoneSaveCase 'listen back to alerts' (New-NvPhoneSaveConfig -Paired -Reply @{ listen = 'always' }) -Was @{ listen = $true } -Form @{ listen = $false }
    New-NvPhoneSaveCase 'a tunnel set' $plain -Form @{ tunnel = 'pc-1' }
    New-NvPhoneSaveCase 'a tunnel off that was never set' $plain -Was @{ tunnel = 'pc' } -Form @{ tunnel = '' }

    New-NvPhoneSaveCase 'a relay for a paired phone' $paired -Form @{ relay = 'https://relay.example' }
    New-NvPhoneSaveCase 'a second relay keeps the pairing''s' (New-NvPhoneSaveConfig -Paired -Reply @{ relay = 'https://relay.example'; pairedRelay = '' }) -Was @{ relay = 'https://relay.example' } -Form @{ relay = 'https://two.example' }
    New-NvPhoneSaveCase 'back to the pairing''s relay: no warning' (New-NvPhoneSaveConfig -Paired -Reply @{ relay = 'https://two.example'; pairedRelay = 'https://relay.example' }) -Was @{ relay = 'https://two.example' } -Form @{ relay = 'https://relay.example' }
    New-NvPhoneSaveCase 'a paired relay with no note gets one' (New-NvPhoneSaveConfig -Paired -Reply @{ relay = 'https://relay.example' }) -Was @{ relay = 'https://relay.example' } -Form @{ relay = '' }
    New-NvPhoneSaveCase 'a relay with no phone paired' $plain -Form @{ relay = 'https://Relay.example:443/x/' }

    New-NvPhoneSaveCase 'usage thresholds with the event off' (New-NvPhoneSaveConfig -More @{ phoneEvents = @('done') }) -Was @{ events = @('done') } -Form @{ usageAt = '75, 90'; reset = $false }
    New-NvPhoneSaveCase 'usage off' $plain -Form @{ usage = $false }
    New-NvPhoneSaveCase 'tasks' $plain -Form @{ tasks = $false; taskMin = '90' }
    New-NvPhoneSaveCase 'quiet hours on with urgent' $plain -Form @{ quietHours = $true; from = '23:00'; to = '7:00'; urgent = @('done', 'failed') }
    New-NvPhoneSaveCase 'quiet hours, nothing urgent' (New-NvPhoneSaveConfig -More @{ quietHours = [ordered]@{ from = '00:00'; to = '07:00'; urgent = @('failed'); extra = 1 } }) -Was @{ quietHours = $true } -Form @{ urgent = @(); urgentUsable = @('failed') }
    New-NvPhoneSaveCase 'quiet hours off' (New-NvPhoneSaveConfig -More @{ quietHours = [ordered]@{ from = '00:00'; to = '07:00' } }) -Was @{ quietHours = $true } -Form @{ quietHours = $false }

    New-NvPhoneSaveCase 'permit, no phone paired' $plain -Form @{ permit = $true }
    New-NvPhoneSaveCase 'permit, replies off' (New-NvPhoneSaveConfig -Paired -Reply @{ on = $false }) -Was @{ replyOn = $false } -Form @{ permit = $true }
    New-NvPhoneSaveCase 'permit, paired' $paired -Form @{ permit = $true }
    New-NvPhoneSaveCase 'permit off' (New-NvPhoneSaveConfig -More @{ permit = [ordered]@{ on = $true; waitMinutes = 3 } }) -Was @{ permit = $true } -Form @{ permit = $false }
    New-NvPhoneSaveCase 'the last warning is the one shown' $plain -Form @{ commandLinks = $true; permit = $true }

    New-NvPhoneSaveCase 'a relay past ASCII' $plain -Form @{ relay = "https://r$([char]0xE9)lay.example" } -Declines 'both'
    New-NvPhoneSaveCase 'approvals in your chats' $plain -Form @{ permitChats = $false } -Declines 'both'
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    $calls = [System.Collections.Generic.List[string]]::new()
    function Write-ChatqPhoneSetupLog { }
    function Get-ChatqPhoneSetupRead { return @{ form = @{}; reply = @{} } }
    function Reset-ChatqReplyCursor { param([switch]$Close) [void]$calls.Add($(if ($Close) { 'cursor-close' } else { 'cursor-back' })) }
    function Test-ChatqHeldWaiting { [void]$calls.Add('held'); return $false }
    function Start-ChatqReplyStanding { [void]$calls.Add('standing-on'); return $false }
    function Stop-ChatqReplyStanding { [void]$calls.Add('standing-off'); return $false }
    function Start-ChatqWatcherProcess { [void]$calls.Add('watcher') }
    function Test-ChatqWatcherAlive { return $true }
    function Set-ChatqPermitChats { [void]$calls.Add('permit-chats') }
    function Sync-ChatqPermitCliHooks { }
    function Set-ChatqAskChanges { [void]$calls.Add('ask') }
    if ($In.config) {
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $script:ChatqConfigPath) -Force
        [System.IO.File]::WriteAllText($script:ChatqConfigPath, (ConvertTo-NvJson (Expand-NvPhoneSaveSecret $In.config)), (New-Object System.Text.UTF8Encoding $false))
    }
    $r = Invoke-ChatqPhoneSetupOp ([pscustomobject]@{ op = 'save'; form = $In.form; was = $In.was; pair = [bool]$In.pair })
    $after = $null
    if (Test-Path -LiteralPath $script:ChatqConfigPath) { $after = Hide-NvPhoneSaveSecret ([System.IO.File]::ReadAllText($script:ChatqConfigPath) | ConvertFrom-Json) }
    $warn = $null
    if ($r['warn']) { $warn = [ordered]@{ text = $r.warn.text; code = $r.warn.code } }
    return [ordered]@{
        ok = [bool]$r.ok; code = $r.code; error = $r.error; nothing = [bool]$r['nothing']; warn = $warn
        next = $(if ($r['next']) { [ordered]@{ pair = [bool]$r.next.pair; ask = $r.next.ask; askHeld = [bool]$r.next.askHeld } } else { $null })
        messages = @(@($r['messages']) | Where-Object { $_ -and $_.tone -eq 'warn' } | ForEach-Object { [ordered]@{ text = $_.text; code = $_.code } })
        config = $after
        calls = @($calls)
    }
}
